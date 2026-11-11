<?php

namespace App\Services\Workflow;

use App\Models\WorkspaceWorkflow;
use Illuminate\Support\Str;
use InvalidArgumentException;

class WorkflowStateMachine
{
    public function createWorkflow(
        string $title,
        ?string $description = null,
        array $steps = [],
        array $initialContext = [],
        ?string $createdBy = null
    ): WorkspaceWorkflow {
        $trimmedTitle = trim($title);
        if ($trimmedTitle === '') {
            throw new InvalidArgumentException('Judul workflow tidak boleh kosong.');
        }

        if (empty($steps)) {
            $steps = $this->defaultSoftwarePipeline();
        }

        $normalizedSteps = $this->normalizeSteps($steps);

        return WorkspaceWorkflow::create([
            'uuid' => (string) Str::uuid(),
            'title' => $trimmedTitle,
            'description' => $description,
            'status' => 'active',
            'current_step_index' => 0,
            'steps' => $normalizedSteps,
            'context' => array_merge(['step_outputs' => []], $initialContext),
            'created_by' => $createdBy ?? 'System',
        ]);
    }

    public function advanceStep(WorkspaceWorkflow $workflow, array $stepResult = []): WorkspaceWorkflow
    {
        if ($workflow->status !== 'active') {
            throw new InvalidArgumentException("Workflow tidak dalam status aktif (status: {$workflow->status}).");
        }

        $steps = $workflow->steps ?? [];
        $currentIndex = $workflow->current_step_index;

        if (! isset($steps[$currentIndex])) {
            throw new InvalidArgumentException("Langkah ke-{$currentIndex} tidak ditemukan pada workflow.");
        }

        $step = $steps[$currentIndex];
        $step['status'] = 'completed';
        $step['completed_at'] = now()->toISOString();
        $step['output'] = $stepResult;
        $steps[$currentIndex] = $step;

        $context = $workflow->context ?? [];
        $stepOutputs = $context['step_outputs'] ?? [];
        $stepOutputs[$step['step_id']] = [
            'role' => $step['role'] ?? 'unknown',
            'title' => $step['title'] ?? '',
            'result' => $stepResult,
            'completed_at' => $step['completed_at'],
        ];
        $context['step_outputs'] = $stepOutputs;

        $nextIndex = $currentIndex + 1;
        if ($nextIndex < count($steps)) {
            $steps[$nextIndex]['status'] = 'in_progress';
            $steps[$nextIndex]['started_at'] = now()->toISOString();
            $workflow->current_step_index = $nextIndex;
        } else {
            $workflow->status = 'completed';
            $workflow->completed_at = now();
        }

        $workflow->steps = $steps;
        $workflow->context = $context;
        $workflow->save();

        return $workflow;
    }

    public function failCurrentStep(WorkspaceWorkflow $workflow, string $reason): WorkspaceWorkflow
    {
        $steps = $workflow->steps ?? [];
        $currentIndex = $workflow->current_step_index;

        if (isset($steps[$currentIndex])) {
            $steps[$currentIndex]['status'] = 'failed';
            $steps[$currentIndex]['completed_at'] = now()->toISOString();
            $steps[$currentIndex]['output'] = ['error' => $reason];
        }

        $workflow->status = 'failed';
        $workflow->steps = $steps;
        $workflow->save();

        return $workflow;
    }

    public function pauseWorkflow(WorkspaceWorkflow $workflow): WorkspaceWorkflow
    {
        if ($workflow->status !== 'active') {
            throw new InvalidArgumentException("Hanya workflow aktif yang dapat di-pause (status: {$workflow->status}).");
        }

        $workflow->status = 'paused';
        $workflow->save();

        return $workflow;
    }

    public function resumeWorkflow(WorkspaceWorkflow $workflow): WorkspaceWorkflow
    {
        if ($workflow->status !== 'paused') {
            throw new InvalidArgumentException("Hanya workflow paused yang dapat di-resume (status: {$workflow->status}).");
        }

        $workflow->status = 'active';
        $workflow->save();

        return $workflow;
    }

    public function defaultSoftwarePipeline(): array
    {
        return [
            [
                'role' => 'architect',
                'title' => 'Spesifikasi & Rencana Arsitektur',
                'instructions' => 'Rancang arsitektur sistem, skema data, dan batasan teknis.',
            ],
            [
                'role' => 'backend',
                'title' => 'Implementasi Backend & API',
                'instructions' => 'Buat migrasi database, model, service logic, dan endpoint API.',
            ],
            [
                'role' => 'frontend',
                'title' => 'Implementasi Frontend & UI',
                'instructions' => 'Buat komponen antarmuka Svelte, store reaktif, dan integrasi API.',
            ],
            [
                'role' => 'qa',
                'title' => 'Verifikasi & Pengujian Kualitas',
                'instructions' => 'Jalankan automated test suite, verifikasi edge cases, dan konfirmasi kelayakan rilis.',
            ],
        ];
    }

    private function normalizeSteps(array $steps): array
    {
        $normalized = [];
        foreach (array_values($steps) as $idx => $step) {
            $stepId = (string) ($step['step_id'] ?? 'step_'.($idx + 1).'_'.substr(md5(uniqid((string) mt_rand(), true)), 0, 8));
            $role = (string) ($step['role'] ?? 'general');
            $title = (string) ($step['title'] ?? 'Langkah '.($idx + 1));
            $instructions = isset($step['instructions']) ? (string) $step['instructions'] : null;

            $normalized[] = [
                'step_id' => $stepId,
                'role' => $role,
                'title' => $title,
                'instructions' => $instructions,
                'assignee_peer_id' => $step['assignee_peer_id'] ?? null,
                'task_id' => $step['task_id'] ?? null,
                'status' => $idx === 0 ? 'in_progress' : 'pending',
                'started_at' => $idx === 0 ? now()->toISOString() : null,
                'completed_at' => null,
                'output' => null,
            ];
        }

        return $normalized;
    }
}
