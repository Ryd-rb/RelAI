WITH input AS (
 SELECT ?1 pid,?2->>'$.op' op,?2->>'$.node' id,?2->>'$.target' target,?2->>'$.kind' kind,?2->>'$.revision' rev,
        ?2->>'$.body' body,?2->>'$.evidence' evidence,?3 job
), change AS (
 SELECT i.*,n.document old,t.document other,
        iif(?2->>'$.direction'='incoming',target,i.id) src,iif(?2->>'$.direction'='incoming',i.id,target) dst
 FROM input i LEFT JOIN knowledge_documents n ON n.project=i.pid AND n.id=i.id
 LEFT JOIN knowledge_documents t ON t.project=i.pid AND t.id=i.target
)
SELECT old AS "old:json",other AS "other:json",src,dst,op,kind,
 CASE
 WHEN old IS NULL THEN 'Select a current project knowledge node'
 WHEN json_type(?2,'$.revision') IS NOT 'integer' OR rev IS NOT old->>'$.revision' THEN 'Knowledge node revision changed'
 WHEN op IS NULL OR (job IS NOT NULL AND op<>'amend') OR op NOT IN ('review','amend','link','unlink') THEN 'Unknown knowledge graph operation'
 WHEN op='amend' AND (json_type(?2,'$.body') IS NOT 'text' OR single_line(body)='' OR length(CAST(body AS BLOB))>16384) THEN 'Enter up to 16 KiB of knowledge text'
 WHEN op='amend' AND body=old->>'$.body' THEN 'The knowledge text is unchanged'
 WHEN op IN ('link','unlink') AND (id=target OR kind IS NULL OR kind NOT IN ('implements','references','defines','relates','depends','evidences')) THEN 'Select a different node and a relationship type'
 WHEN op IN ('link','unlink') AND other IS NULL THEN 'Relationship target is unavailable'
 WHEN job IS NOT NULL AND (json_type(?2,'$.evidence') IS NOT 'text' OR single_line(evidence)='' OR length(CAST(evidence AS BLOB))>4096) THEN 'Provide a bounded source reference for an agent amendment'
 END error FROM change
