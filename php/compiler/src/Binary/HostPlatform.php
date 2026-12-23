<?php

declare(strict_types=1);

namespace Seampact\Compiler\Binary;

/**
 * The host as PHP reports it: `PHP_OS_FAMILY` and `php_uname('m')`. The table maps it to a release asset; any other
 * host is refused by name. The Linux builds are static, so the C library of the host does not matter.
 */
final readonly class HostPlatform
{
    private const ASSETS = [
        'Linux x86_64' => ReleaseAssets::LINUX_X64,
        'Linux aarch64' => ReleaseAssets::LINUX_ARM64,
        'Darwin x86_64' => ReleaseAssets::DARWIN_X64,
        'Darwin arm64' => ReleaseAssets::DARWIN_ARM64,
        'Windows AMD64' => ReleaseAssets::WIN32_X64,
    ];

    public function __construct(public string $osFamily, public string $machine)
    {
    }

    public static function current(): self
    {
        return new self(PHP_OS_FAMILY, php_uname('m'));
    }

    public function isWindows(): bool
    {
        return $this->osFamily === 'Windows';
    }

    public function name(): string
    {
        return "{$this->osFamily} {$this->machine}";
    }

    /** @throws BinaryRefusedException `binary.platform-unsupported`, naming the OS and the arch */
    public function assetName(): string
    {
        $asset = self::ASSETS[$this->name()] ?? null;

        if ($asset === null) {
            throw BinaryRefusedException::of(
                BinaryFailureCode::PlatformUnsupported,
                "The seampact binary has no build for this host, {$this->name()}; it is built for "
                    . implode(', ', array_keys(self::ASSETS)) . '.',
                'Run seampact on one of these platforms, or point `extra.seampact.binary.path` at your own build of '
                    . 'the binary, with its `sha256`.',
            );
        }

        return $asset;
    }
}
