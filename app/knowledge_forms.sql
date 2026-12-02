WITH selected AS (SELECT ?1->>'$.selected.id' node,?1->>'$.selected.revision' revision,?1->>'$.selected.body' body),
targets AS (SELECT json_group_array(json(value)) choices FROM selected,json_each(?1,'$.choices') WHERE value->>'$.value'<>node)
SELECT json_object('op','knowledge_graph','label','Save node content','fixed',json_object('node',node,'revision',revision,'op','amend'),
 'fields',json_array(json_object('type','textarea','name','body','label','Node content','initial',body,'required',json('true')))) AS "form:json"
 FROM selected WHERE node IS NOT NULL
UNION ALL
SELECT json_object('op','knowledge_graph','label','Save relationship','fixed',json_object('node',node,'revision',revision),
 'fields',json_array(
   json_object('type','select','name','op','label','Relationship action','choices',json('[{"label":"Add or verify link","value":"link"},{"label":"Remove link","value":"unlink"}]')),
   json_object('type','select','name','direction','label','Direction','choices',json('[{"label":"From this node","value":"outgoing"},{"label":"To this node","value":"incoming"}]')),
   json_object('type','select','name','kind','label','Relationship type','choices',json('["implements","references","defines","relates","depends","evidences"]')),
   json_object('type','select','name','target','label','Other node','choices',json(choices)))) AS "form:json"
 FROM selected,targets WHERE node IS NOT NULL AND json_array_length(choices)>0
