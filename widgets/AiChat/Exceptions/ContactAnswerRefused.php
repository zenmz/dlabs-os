<?php

namespace App\Widgets\AiChat\Exceptions;

use RuntimeException;

/** Penolakan jalur kontak P2P; pesannya aman diteruskan ke kontak apa adanya. */
class ContactAnswerRefused extends RuntimeException {}
