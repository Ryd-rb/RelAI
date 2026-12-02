WITH scope AS (
    SELECT r.id,r.project,r.revision,r.state,p.discriminator
      FROM requests r JOIN projects p ON p.id=r.project
     WHERE r.id=?1 AND r.project=?2
), members AS (
    SELECT s.discriminator AS session,'RelAI' AS name,NULL AS assignment,0 AS position
      FROM scope s
    UNION ALL
    SELECT b.id,
           upper(substr(b.role,1,1))||replace(substr(b.role,2),'_',' ')||
             CASE WHEN count(*) OVER (PARTITION BY b.role)>1
                  THEN ' '||row_number() OVER (PARTITION BY b.role ORDER BY b.rowid) ELSE '' END,
           substr(single_line(coalesce(b.task->>'$.assignment',b.task->>'$.summary','')),1,220),b.rowid
      FROM scope s JOIN branches b ON b.request=s.id AND b.revision=s.revision
    UNION ALL
    SELECT i.session,'Workflow improver',NULL,9223372036854775807
      FROM scope s JOIN improvements i ON i.request=s.id
), scoped_jobs AS MATERIALIZED (
    SELECT j.id,j.session,j.kind,j.state,j.rowid AS sequence,j.attempt,
           CASE WHEN j.kind='tool' THEN j.receipt->>'$.error' IS NOT NULL
               OR j.receipt->>'$.state' IN ('conflict','failed','rejected','uncertain') END AS tool_error,
           j.input->>'$.arguments.tool' AS tool
      FROM scope s JOIN jobs j ON j.request=s.id AND j.project=s.project AND j.revision=s.revision
     WHERE j.state!='superseded'
), active AS (
    SELECT j.*,row_number() OVER (PARTITION BY j.session ORDER BY
        CASE j.state WHEN 'executing' THEN 0 WHEN 'running' THEN 1 WHEN 'sealing' THEN 2
           WHEN 'sealed' THEN 2 WHEN 'queued' THEN 3 WHEN 'publishing' THEN 3
           WHEN 'held' THEN 4 WHEN 'uncertain' THEN 4 WHEN 'waiting' THEN 5 ELSE 6 END,
        j.sequence DESC) AS priority
     FROM scoped_jobs j
), tool_steps AS (
    SELECT j.session,j.sequence,
           CASE
             WHEN j.tool IN ('fs.read','artifact.read','document.read','sheet.read','media.read') THEN 'Read files'
             WHEN j.tool IN ('fs.search','fs.find','project.semantic_find','code.references','code.symbols') THEN 'Searched project'
             WHEN j.tool IN ('fs.list','fs.stat','project.info') THEN 'Inspected project'
             WHEN j.tool='patch.propose' THEN 'Checked patch'
             WHEN j.tool='git.push' THEN 'Checked remote push'
             WHEN j.tool='connector.write' THEN 'Ran connector write'
             WHEN j.tool LIKE 'verify.%' THEN 'Ran project checks'
             ELSE 'Ran a project tool'
           END AS step,
           CASE WHEN j.tool_error THEN ' · needs attention' END AS outcome
      FROM scoped_jobs j
     WHERE j.kind='tool' AND j.state='accepted'
), agent AS (
    SELECT m.*,s.state AS request_state,j.state AS job_state,u.attempt IS NOT NULL AS observed,
           CASE
             WHEN j.state='executing' THEN CASE
                  WHEN j.tool IN ('fs.read','artifact.read','document.read','sheet.read','media.read') THEN 'Reading files'
                  WHEN j.tool IN ('fs.search','fs.find','project.semantic_find','code.references','code.symbols') THEN 'Searching project'
                  WHEN j.tool='patch.propose' THEN 'Checking and applying patch'
                  WHEN j.tool='git.push' THEN 'Pushing branch'
                  WHEN j.tool='connector.write' THEN 'Sending connector request'
                  WHEN j.tool LIKE 'verify.%' THEN 'Checking project'
                  ELSE 'Running a project tool' END
             WHEN j.state='running' THEN
                  (CASE WHEN j.kind='review' THEN 'Reviewing worker results' ELSE 'Waiting for model' END)||
                  CASE WHEN t.started<=unixepoch()-15
                       THEN ' · '||(((unixepoch()-t.started)/15)*15)||'s elapsed' ELSE '' END
             WHEN j.state IN ('sealing','sealed') THEN 'Preparing model request'
             WHEN j.state='queued' THEN CASE WHEN j.kind='tool' THEN 'Tool queued' ELSE 'Queued' END
             WHEN j.state='publishing' THEN 'Queued'
             WHEN j.state IN ('held','uncertain') THEN 'Needs attention'
             WHEN s.state='cancelled' THEN 'Stopped'
             WHEN a.state='reported' THEN CASE a.payload->>'$.outcome'
                  WHEN 'published' THEN 'Correction published'
                  WHEN 'deferred' THEN 'Candidate deferred'
                  ELSE 'No workflow change' END
             WHEN s.state='completed' AND m.session=s.discriminator THEN
                  CASE WHEN EXISTS(SELECT 1 FROM finals f WHERE f.request=s.id AND f.released=1)
                       THEN 'Answer sent' ELSE 'Saving answer' END
             WHEN EXISTS(SELECT 1 FROM questions q WHERE q.request=s.id AND q.revision=s.revision
                    AND q.session=m.session AND q.state!='answered') THEN 'Waiting for reply'
             WHEN j.state='waiting' THEN 'Waiting on a dependency'
             WHEN b.accepted IS NOT NULL AND s.state='open' THEN 'Report ready'
             WHEN b.accepted IS NOT NULL OR s.state='completed' THEN 'Finished'
             WHEN j.state='accepted' AND EXISTS(SELECT 1 FROM actions a JOIN scoped_jobs owner
                    ON owner.id=a.job WHERE owner.session=m.session AND a.state='held')
                  THEN 'Needs attention'
             WHEN s.state='open' THEN 'Waiting for next step'
             ELSE 'Stopped'
           END AS status,
           CASE WHEN j.state='running' THEN u.summary END AS current_update,
           (SELECT mu.summary FROM scoped_jobs owner JOIN model_updates mu ON mu.attempt=owner.attempt
             WHERE owner.session=m.session AND owner.state='accepted'
               AND mu.summary NOT IN ('Connecting to provider…','Provider started. Waiting for a response…')
             ORDER BY owner.sequence DESC LIMIT 1) AS last_update,
           substr(single_line(coalesce(nullif(a.payload->>'$.summary',''),a.payload->>'$.findings','')),1,220) AS report,
           (SELECT group_concat(step, ' · ') FROM (
               SELECT step||coalesce(outcome,'') AS step FROM tool_steps
                WHERE session=m.session ORDER BY sequence DESC LIMIT 3)) AS recent_tools
      FROM scope s CROSS JOIN members m
      LEFT JOIN active j ON j.session=m.session AND j.priority=1
      LEFT JOIN attempts t ON t.id=j.attempt
      LEFT JOIN model_updates u ON u.attempt=t.id
      LEFT JOIN branches b ON b.id=m.session AND b.request=s.id AND b.revision=s.revision
      LEFT JOIN actions a ON a.id=coalesce(b.report,(
        SELECT report.id FROM actions report JOIN scoped_jobs owner ON owner.id=report.job
        WHERE owner.session=m.session AND report.state='reported' AND report.kind='RESULT'
        ORDER BY owner.sequence DESC,report.rowid DESC LIMIT 1))
)
SELECT session,name,status,
       request_state='open' OR EXISTS(SELECT 1 FROM agent running
            WHERE running.job_state IN ('running','executing','queued','sealing','sealed','publishing')) AS live,
       trim(coalesce(nullif(assignment,'')||char(10),'')||
            coalesce(nullif(coalesce(current_update,last_update),'')||char(10),'')||
            coalesce(nullif(report,'')||char(10),'')||
            coalesce('Recent steps: '||recent_tools,''),char(10)) AS detail
  FROM agent
 WHERE request_state='open' OR EXISTS(SELECT 1 FROM agent activity
          WHERE activity.assignment IS NOT NULL OR activity.observed OR activity.last_update IS NOT NULL
             OR activity.report!=''
             OR activity.current_update IS NOT NULL OR activity.recent_tools IS NOT NULL
             OR activity.job_state IN ('running','executing','queued','sealing','sealed','publishing','held','uncertain'))
 ORDER BY position
