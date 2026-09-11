<?php

namespace App\Plugins\DSystem\Mcp\Tools;

use App\Plugins\DSystem\Support\DSystemInventory;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;

/**
 * READ. Daftar widget & plugin yang terpasang di workspace (slug, nama, deskripsi,
 * apakah punya migrasi, apakah bisa dicopot).
 */
class ListItemsTool extends Tool
{
    protected string $name = 'dsystem.list_items';

    protected string $description = 'Daftar widget & plugin yang terpasang di workspace ini, beserta status removable-nya. Pakai saat user tanya "plugin/widget apa saja yang terpasang".';

    public function handle(Request $request, DSystemInventory $inventory): Response
    {
        return Response::json($inventory->all());
    }
}
