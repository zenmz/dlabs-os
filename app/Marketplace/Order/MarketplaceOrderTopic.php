<?php

namespace App\Marketplace\Order;

/**
 * Jenis pesan pemenuhan barang fisik. **App mailbox-nya sama** dengan order lisensi
 * (`OrderTopic::APP` = `dmarket-order`) — yang membedakan cuma `msg_type`, persis
 * cara kernel memang dirancang (satu app, banyak tipe pesan).
 *
 * Karena tipe pesan menentukan service mana yang menanganinya, ia juga menentukan
 * vertikal record yang lahir di penerima. Itu aman justru karena state machine
 * marketplace tak punya jalan ke `approved`: pesan bertipe marketplace tak bisa
 * menyeret node ini menerbitkan lisensi apa pun.
 */
final class MarketplaceOrderTopic
{
    public const string MSG_ORDER_REQUEST = 'listing-order-request';

    public const string MSG_ORDER_ACCEPTED = 'listing-order-accepted';

    /** Alamat & kontak penerima — PII, hanya lewat mailbox, hanya sesudah Accepted. */
    public const string MSG_CONTACT = 'order-contact';

    public const string MSG_SHIPPED = 'order-shipped';

    public const string MSG_RECEIVED = 'order-received';

    public const string MSG_DISPUTE = 'order-dispute';
}
