WITH job AS MATERIALIZED (
 SELECT j.project,j.request,r.intent,j.input,j.kind FROM jobs j JOIN requests r ON r.id=j.request AND r.revision=j.revision
 WHERE j.id=?1 AND (r.state='open' OR (r.state='completed' AND j.role='workflow_improver'))
), replies AS (
 SELECT substr(json_extract(j.receipt,'$.actions'),1,4096) body FROM jobs j JOIN job ON job.request=j.request
 WHERE (j.id<>?1 OR ?2) AND j.state='accepted' AND j.receipt IS NOT NULL AND j.revision=(SELECT revision FROM requests WHERE id=j.request)
 AND j.kind<>'tool' ORDER BY j.rowid DESC LIMIT 3
), inputs AS (
 SELECT intent body FROM job UNION ALL SELECT x.value FROM job,json_each(job.input) x
 WHERE x.key IN ('text','task','assignment','original_assignment','payload','review','summary','result') AND x.type<>'null'
 UNION ALL SELECT body FROM replies
), terms AS MATERIALIZED (
 SELECT DISTINCT w.value word FROM inputs,json_each(unicode_words(substr(CAST(coalesce(body,'') AS TEXT),1,12000))) w
 WHERE length(CAST(w.value AS BLOB)) BETWEEN 3 AND 128 AND w.value NOT IN knowledge_stop_words
), prior AS MATERIALIZED (
 SELECT DISTINCT ids.value id FROM (SELECT c.nodes FROM ontology_checkpoints c JOIN jobs j ON j.id=c.job
 JOIN job ON c.request=job.request ORDER BY j.rowid DESC LIMIT 3) c,json_each(c.nodes) ids
), candidates AS MATERIALIZED (
 SELECT n.id,n.label,n.path,n.body,n.trust,n.document FROM knowledge_documents n JOIN job ON n.project=job.project
 WHERE n.request IS NULL OR n.request=job.request OR n.current_human_verified=1 ORDER BY trust DESC,label,id LIMIT 5500
), scored AS MATERIALIZED (
 SELECT *,9*(SELECT count(DISTINCT value) FROM json_each(unicode_words(substr(label,1,12000))) WHERE value IN terms)
 +4*(SELECT count(DISTINCT value) FROM json_each(unicode_words(substr(coalesce(path,''),1,12000))) WHERE value IN terms)
 +(SELECT count(DISTINCT value) FROM json_each(unicode_words(substr(body,1,1100))) WHERE value IN terms) rank
 FROM candidates WHERE EXISTS(SELECT 1 FROM terms)
), best AS MATERIALIZED (
 SELECT json_set(document,'$.body',substr(body,1,700)) doc, row_number() OVER (ORDER BY rank+(id IN prior) DESC,trust DESC,id) pos
 FROM scored WHERE rank>0 ORDER BY pos LIMIT 12
), budget AS (SELECT doc,pos,sum(length(CAST(doc AS BLOB))+1) OVER(ORDER BY pos)+1 bytes FROM best)
SELECT (SELECT project FROM job) project,(SELECT kind FROM job) checkpoint,
 (SELECT json_group_array(json(doc) ORDER BY pos) FROM budget WHERE bytes<=22528) AS "nodes:json"
