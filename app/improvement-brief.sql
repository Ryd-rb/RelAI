WITH foreground AS MATERIALIZED (
  SELECT id,kind,state,input,receipt,rowid
  FROM jobs
  WHERE project=?1 AND request=?2 AND revision=?3 AND role!='workflow_improver'
), tool_jobs AS MATERIALIZED (
  SELECT id AS job,input->>'$.action' AS action,
    substr(coalesce(input->>'$.arguments.tool',input->>'$.operation'),1,128) AS tool,
    substr(receipt->>'$.version',1,128) AS version,state,
    CASE WHEN receipt->>'$.error' IS NOT NULL
           OR receipt->>'$.state' IN ('conflict','failed','rejected','uncertain') THEN 'error'
         WHEN receipt->>'$.tool' LIKE 'verify.%'
              AND (receipt->>'$.value.error' IS NOT NULL OR receipt->>'$.value.passed'=0)
           THEN 'failed_check'
         WHEN (input->>'$.operation'='tool_test' AND receipt->>'$.passed'=0)
              OR (input->>'$.operation'='tool_qualify' AND receipt->>'$.active'=0)
           THEN 'failed_check'
         WHEN state='accepted' THEN 'recorded'
         ELSE state END AS outcome,
    rowid
  FROM foreground WHERE kind='tool'
)
SELECT
  (SELECT count(*) FROM attempts a JOIN foreground f ON f.id=a.job) AS model_attempts,
  (SELECT count(*) FROM actions a JOIN foreground f ON f.id=a.job WHERE a.state='held') AS held_actions,
  (SELECT count(*) FROM actions a JOIN foreground f ON f.id=a.job WHERE a.kind='ASK' AND a.state!='held') AS questions,
  (SELECT count(*) FROM tool_jobs) AS tool_jobs,
  (SELECT count(*) FROM tool_jobs WHERE outcome IN ('error','failed_check','held','uncertain')) AS tool_problems,
  (SELECT json_group_array(json_object(
    'job',job,'action',action,'tool',tool,'version',version,'state',state,'outcome',outcome
  )) FROM (
    SELECT * FROM tool_jobs
    ORDER BY (outcome IN ('error','failed_check','held','uncertain')) DESC,rowid DESC LIMIT 8
  )) AS "tool_evidence:json"
