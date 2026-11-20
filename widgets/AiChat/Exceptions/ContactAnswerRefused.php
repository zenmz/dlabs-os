<?php

namespace App\Widgets\AiChat\Exceptions;

use RuntimeException;

/** P2P contact-path refusal; the message is safe to forward to the contact verbatim. */
class ContactAnswerRefused extends RuntimeException {}
