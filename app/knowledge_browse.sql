WITH q AS (SELECT unicode_fold(substr(trim(coalesce(?2->>'$.query','')),1,200)) query,
 min(5500,max(0,coalesce(?2->>'$.offset',0))) offset),
matches AS (
 SELECT id,label,kind,trust,row_number() OVER(PARTITION BY kind ORDER BY trust DESC,label,id) position
 FROM knowledge_nodes,q WHERE project=?1 AND instr(unicode_fold(label||' '||coalesce(path,'')||' '||substr(body,1,1600)),query)>0
), page AS MATERIALIZED (
 SELECT id FROM matches ORDER BY position,kind,trust DESC,label,id LIMIT 121 OFFSET (SELECT offset FROM q)
), selected AS (SELECT id,document FROM knowledge_documents WHERE project=?1 AND id=?2->>'$.selected'),
neighbours AS (SELECT id FROM knowledge_nodes WHERE project=?1 AND id IN (
 SELECT target FROM ontology_edges JOIN selected ON source=id WHERE project=?1 AND hidden=0
 UNION SELECT source FROM ontology_edges JOIN selected ON target=id WHERE project=?1 AND hidden=0
) ORDER BY kind,label,id LIMIT 60),
visible AS (SELECT id FROM (SELECT * FROM page LIMIT 120) UNION SELECT id FROM selected UNION SELECT id FROM neighbours),
docs AS MATERIALIZED (SELECT n.id,n.document,n.kind,n.label FROM knowledge_documents n JOIN visible USING(id) WHERE n.project=?1 ORDER BY n.id)
SELECT (SELECT json_group_array(json(document)) FROM docs) AS "visible:json",
 (SELECT json_group_array(json_object('label',label||' · '||kind,'value',id)) FROM docs) AS "choices:json",
 (SELECT json_group_array(json_object('id',id,'kind',kind,'label',label)) FROM docs) AS "nodes:json",
 (SELECT document FROM selected) AS "selected:json",
 (SELECT json_object('files',files,'partial',json(iif(partial,'true','false'))) FROM ontology_refreshes WHERE project=?1) AS "status:json",
 iif((SELECT count(*) FROM page)>120,'true','false') AS "has_more:json", (SELECT offset FROM q) AS offset
