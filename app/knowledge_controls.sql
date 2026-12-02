WITH state AS (
 SELECT ?1 pid,coalesce(?2,'') search,?3 result,?3->'$.selected' n,?3->>'$.selected.id' id,?3->>'$.offset' off,
   json_object('action','workspace_select','scope',?1,'name','knowledgeNode') select_node
), relations AS (
 SELECT group_concat(line,char(10)) lines,count(*) cnt FROM (SELECT printf('%s %s · %s · %s',iif(e.value->>'$.from'=state.id,'To','From'),c.value->>'$.label',e.value->>'$.kind',e.value->>'$.origin') line
 FROM state,json_each(result,'$.incident') e JOIN json_each(result,'$.choices') c
 ON c.value->>'$.value'=iif(e.value->>'$.from'=state.id,e.value->>'$.to',e.value->>'$.from') ORDER BY e.key LIMIT 30)
), controls AS (
 SELECT json_object('id','knowledge/search',
   'kind','input',
   'label','Search knowledge, code and specifications',
   'value',search,
   'event',json_object('action','workspace_select','scope',pid,'name','knowledgeQuery')) control FROM state
 UNION ALL
 SELECT json_object('id','knowledge/refresh',
   'kind','button',
   'label','Refresh source index',
   'row','knowledge/navigation',
   'width',166,
   'event',json_object('action','knowledge_action','args',json_object('project',pid,'op','refresh'))) control FROM state
 UNION ALL
 SELECT json_object('id','knowledge/previous',
   'kind','button',
   'label','Previous nodes',
   'row','knowledge/navigation',
   'width',116,
   'event',json_object('action','knowledge_page','scope',pid,'offset',max(0,off-120))) control FROM state WHERE off>0
 UNION ALL
 SELECT json_object('id','knowledge/next',
   'kind','button',
   'label','Next nodes',
   'row','knowledge/navigation',
   'width',116,
   'event',json_object('action','knowledge_page','scope',pid,'offset',off+120)) control FROM state WHERE result->>'$.has_more'
 UNION ALL
 SELECT json_object('id','knowledge/coverage',
   'kind','label',
   'label',CASE WHEN result->>'$.status.files' IS NULL THEN 'Refresh the index to add source files.' ELSE printf('%d source files indexed%s',result->>'$.status.files',iif(result->>'$.status.partial',' · partial coverage','')) END) control FROM state
 UNION ALL
 SELECT json_object('id',pid||'/knowledge/scene',
   'kind','graph3d',
   'label','Knowledge graph',
   'lines',18,
   'value',result->'$.scene',
   'event',json(select_node)) control FROM state
 UNION ALL
 SELECT json_object('id','knowledge/empty',
   'kind','label',
   'label','No matching knowledge nodes.') control FROM state WHERE json_array_length(result,'$.choices')=0
 UNION ALL
 SELECT json_object('id','knowledge/node',
   'kind','list',
   'label','Browse nodes',
   'value',id,
   'choices',result->'$.choices',
   'lines',5,
   'event',json(select_node)) control FROM state WHERE json_array_length(result,'$.choices')>0
 UNION ALL
 SELECT json_object('id','knowledge/selection',
   'kind','heading',
   'label',n->>'$.label') control FROM state WHERE id IS NOT NULL
 UNION ALL
 SELECT json_object('id','knowledge/trust',
   'kind','label',
   'label',printf('%s · %s · Trust %d · Revision %d · Human reviews %d',n->>'$.kind',n->>'$.origin',n->>'$.trust',n->>'$.revision',n->>'$.human_reviews')
 || iif(n->>'$.human_amended',' · Human amendment recorded','') || iif(n->>'$.current_human_verified',' · Current text verified by a human','')
 || coalesce(' · Last change: '||(n->>'$.actor'),'')) control FROM state WHERE id IS NOT NULL
 UNION ALL
 SELECT json_object('id','knowledge/source',
   'kind','detail',
   'value',iif(n->>'$.path' IS NULL,'Source turn '||(n->>'$.source_job'),printf('%s · bytes %d–%d · SHA-256 %s',n->>'$.path',n->>'$.start',n->>'$.end',n->>'$.digest')),
   'lines',2,
   'role','body') control FROM state WHERE coalesce(n->>'$.path',n->>'$.source_job') IS NOT NULL
 UNION ALL
 SELECT json_object('id','knowledge/amendment-source',
   'kind','detail',
   'value',n->>'$.evidence',
   'lines',2,
   'role','body') control FROM state WHERE n->>'$.evidence' IS NOT NULL
 UNION ALL
 SELECT json_object('id','knowledge/review',
   'kind','button',
   'label','Verify node',
   'row','knowledge/review-actions',
   'width',166,
   'event',json_object('action','knowledge_action','args',json_object('project',pid,'op','review','node',id,'revision',n->>'$.revision'))) control FROM state WHERE id IS NOT NULL
 UNION ALL
 SELECT json_object('id','knowledge/deselect',
   'kind','button',
   'label','Clear selection',
   'row','knowledge/review-actions',
   'width',150,
   'event',json(select_node)) control FROM state WHERE id IS NOT NULL
 UNION ALL
 SELECT json_object('id','knowledge/relations-title',
   'kind','heading',
   'label','Relationships') control FROM state WHERE (SELECT cnt FROM relations)>0
 UNION ALL
 SELECT json_object('id','knowledge/relationships',
   'kind','detail',
   'value',(SELECT lines FROM relations),
   'lines',(SELECT min(cnt,7) FROM relations),
   'role','body') control FROM state WHERE (SELECT cnt FROM relations)>0
) SELECT control AS "control:json" FROM controls
