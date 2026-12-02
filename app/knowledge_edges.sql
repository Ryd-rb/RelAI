WITH visible AS MATERIALIZED (
 SELECT value->>'$.id' id,value->>'$.kind' kind,value->>'$.label' label,value->>'$.body' body FROM json_each(?2)
), edited AS MATERIALIZED (
 SELECT e.source,e.target,e.kind,e.hidden FROM ontology_edges e JOIN visible f ON f.id=e.source JOIN visible t ON t.id=e.target WHERE e.project=?1
), symbols AS (
 SELECT id,kind,unicode_fold(label) word,row_number() OVER(PARTITION BY unicode_fold(label) ORDER BY id) position
 FROM visible WHERE length(CAST(label AS BLOB))>=3 AND json_array_length(unicode_words(label))=1
), mentioned AS MATERIALIZED (
 SELECT DISTINCT n.id,n.kind,w.value word FROM visible n,json_each(unicode_words(substr(n.body,1,12000))) w
 WHERE length(CAST(w.value AS BLOB)) BETWEEN 3 AND 128 AND w.value NOT IN knowledge_stop_words
), inferred AS (
 SELECT iif(m.kind='specification' AND s.kind='code',s.id,m.id) source,
        iif(m.kind='specification' AND s.kind='code',m.id,s.id) target,
        CASE WHEN m.kind='specification' AND s.kind='code' THEN 'implements'
             WHEN m.kind='observation' THEN 'evidences' ELSE 'references' END kind,'inferred' origin
 FROM mentioned m JOIN symbols s ON s.word=m.word AND s.position<=4 AND m.id<>s.id
), derived AS (
 SELECT f.id source,t.id target,'defines' kind,'dictionary' origin
 FROM definition_parts p JOIN json_each(p.parts) x
 JOIN entries e ON e.id=p.entry AND e.revision=p.revision
 JOIN dictionary_links l ON l.dictionary=e.dictionary AND l.project=?1 AND l.enabled=1
 JOIN visible f ON f.id=json_array('entry',p.entry,p.revision)
 JOIN visible t ON t.id=json_array('entry',x.value->>'$.term.id',x.value->>'$.term.revision')
 WHERE x.value->>'$.term.id' IS NOT NULL AND e.revision=(SELECT max(revision) FROM entries WHERE id=e.id) AND f.id<>t.id
 UNION SELECT * FROM inferred
), edges AS (
 SELECT source,target,kind,'human' origin FROM edited WHERE hidden=0
 UNION SELECT * FROM derived d WHERE NOT EXISTS(SELECT 1 FROM edited e WHERE (e.source,e.target,e.kind)=(d.source,d.target,d.kind))
)
SELECT source AS "from",target AS "to",kind,origin FROM edges ORDER BY origin='inferred',source,target,kind,origin LIMIT ?3
