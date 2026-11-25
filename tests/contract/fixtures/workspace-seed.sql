INSERT INTO workspace_tasks (id, workflow_id, workflow_step_id, uuid, title, description, status, priority, due_date, tags, metadata, completed_at, created_at, updated_at)
VALUES (100, NULL, NULL, '11111111-1111-1111-1111-111111111111', 'Seed Task', 'Description of seed task', 'todo', 'medium', NULL, NULL, NULL, NULL, '2026-11-24 00:00:00', '2026-11-24 00:00:00');

INSERT INTO workspace_activities (id, uuid, activity_type, entity_type, entity_id, entity_uuid, actor_type, actor_name, actor_endpoint_id, summary, details, severity, created_at, updated_at)
VALUES (200, '22222222-2222-2222-2222-222222222222', 'task_created', 'task', 100, '11111111-1111-1111-1111-111111111111', 'user', 'Desktop User', NULL, 'Task Seed Task created.', NULL, 'info', '2026-11-24 00:00:00', '2026-11-24 00:00:00');

INSERT INTO workspace_workflows (id, uuid, title, description, status, current_step_index, steps, context, created_by, completed_at, created_at, updated_at)
VALUES (300, '33333333-3333-3333-3333-333333333333', 'Seed Workflow', 'Seed workflow description', 'active', 0, '[{"step_id":"step_1","role":"architect","title":"Step 1","status":"in_progress"}]', '{"step_outputs":{}}', 'Desktop User', NULL, '2026-11-24 00:00:00', '2026-11-24 00:00:00');
