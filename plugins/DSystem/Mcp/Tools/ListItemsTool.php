<?php

namespace App\Plugins\DSystem\Mcp\Tools;

use App\Plugins\DSystem\Support\DSystemInventory;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;

/** READ. Installed widgets and plugins with slug, name, description, migrations and removable flags. */
class ListItemsTool extends Tool
{
    protected string $name = 'dsystem.list_items';

    protected string $description = 'List of widgets & plugins installed in this workspace, with their removable status. Use when the user asks which plugins/widgets are installed.';

    public function handle(Request $request, DSystemInventory $inventory): Response
    {
        return Response::json($inventory->all());
    }
}
