<?php

use App\Plugins\DMarketOrderApproval\Http\Controllers\DMarketOrderApprovalController;
use Illuminate\Support\Facades\Route;

// {orderId} string manual (bukan route-model-binding), pola sama DMarket/DMarketOps.
Route::prefix('api/plugins/dmarket-order-approval')->name('api.plugins.dmarket-order-approval.')->group(function () {
    Route::get('orders', [DMarketOrderApprovalController::class, 'index'])->name('orders.index');
    Route::post('orders/{orderId}/accept', [DMarketOrderApprovalController::class, 'accept'])->name('orders.accept');
    Route::post('orders/{orderId}/reject', [DMarketOrderApprovalController::class, 'reject'])->name('orders.reject');
    Route::post('orders/{orderId}/expire', [DMarketOrderApprovalController::class, 'expire'])->name('orders.expire');
    Route::post('orders/{orderId}/approve', [DMarketOrderApprovalController::class, 'approve'])->name('orders.approve');
});
