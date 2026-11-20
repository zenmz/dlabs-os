<?php

namespace App\Plugins\DCalendar\Http\Controllers;

use App\Http\Controllers\Controller;
use App\Plugins\DCalendar\Models\Proposal;
use App\Plugins\DCalendar\Support\ProposalDecisions;
use App\Plugins\DCalendar\Support\SharedProjects;
use App\Support\ApiMessage;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;

class ProposalController extends Controller
{
    public function __construct(private ProposalDecisions $decisions, private SharedProjects $projects) {}

    public function index(): JsonResponse
    {
        $this->decisions->sweep();
        $proposals = Proposal::where('status', 'pending')->orderBy('created_at')->get()->map(fn (Proposal $p) => [
            'id' => $p->id,
            'title' => $p->title,
            'sender' => $p->sender,
            'project' => $p->projectRef()->toArray(),
            'can_share' => $this->projects->contains($p->projectRef()->toArray()),
            'duration_minutes' => $p->duration_minutes,
            'candidates' => $this->decisions->withConflicts($p),
            'created_at' => $p->created_at?->utc()->toIso8601String(),
        ]);

        return response()->json(['proposals' => $proposals]);
    }

    public function accept(Request $request, Proposal $proposal): JsonResponse
    {
        $data = $request->validate(['index' => ['required', 'integer', 'min:0'], 'share' => ['sometimes', 'boolean']]);
        $event = $this->decisions->accept($proposal, (int) $data['index'], (bool) ($data['share'] ?? false));
        if ($event === null) {
            return ApiMessage::error('dcalendar::errors.proposal_sender_left');
        }

        return response()->json(['event' => ['id' => $event->id]]);
    }

    public function reject(Proposal $proposal): JsonResponse
    {
        $this->decisions->reject($proposal);

        return response()->json(['ok' => true]);
    }
}
