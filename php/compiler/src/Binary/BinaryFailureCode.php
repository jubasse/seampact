<?php

declare(strict_types=1);

namespace Seampact\Compiler\Binary;

/**
 * Why the launcher does not run the seampact binary, `php.unpatched` being the check of the PHP that runs it; every
 * other problem is the binary's own to report.
 */
enum BinaryFailureCode: string
{
    case Unpublished = 'binary.unpublished';
    case PinMissing = 'binary.pin-missing';
    case PinInvalid = 'binary.pin-invalid';
    case HashMismatch = 'binary.hash-mismatch';
    case FetchFailed = 'binary.fetch-failed';
    case OverrideNotRoot = 'binary.override-not-root';
    case PlatformUnsupported = 'binary.platform-unsupported';
    case PlatformMismatch = 'binary.platform-mismatch';
    case CacheUnavailable = 'binary.cache-unavailable';
    case CacheUnsafe = 'binary.cache-unsafe';
    case StartFailed = 'binary.start-failed';
    case PhpUnpatched = 'php.unpatched';
}
