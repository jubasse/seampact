<?php

declare(strict_types=1);

namespace Seampact\Compiler\Binary;

/**
 * The platform an executable is built for, read from the header of the ELF, Mach-O or PE format and named as PHP names
 * a host (`PHP_OS_FAMILY`, then `php_uname('m')`), so a binary of another platform is refused by name before it starts.
 */
final class BinaryFormat
{
    private const HEADER_BYTES = 4096;

    private const ELF_MAGIC = "\x7fELF";
    private const ELF_MACHINE_OFFSET = 18;
    private const ELF_MACHINES = ["\x3e\x00" => 'x86_64', "\xb7\x00" => 'aarch64'];

    private const MACH_O_64_MAGIC = "\xcf\xfa\xed\xfe";
    private const MACH_O_CPU_OFFSET = 4;
    private const MACH_O_CPUS = ["\x07\x00\x00\x01" => 'x86_64', "\x0c\x00\x00\x01" => 'arm64'];

    private const DOS_MAGIC = 'MZ';
    private const PE_OFFSET_OFFSET = 0x3c;
    private const PE_MAGIC = "PE\0\0";
    private const PE_MACHINES = ["\x64\x86" => 'AMD64', "\x64\xaa" => 'ARM64'];

    private function __construct()
    {
    }

    /** @throws BinaryRefusedException `binary.platform-mismatch` when the header names another platform than `$host` */
    public static function refuseOtherPlatform(string $file, HostPlatform $host): void
    {
        $header = (string) file_get_contents($file, false, null, 0, self::HEADER_BYTES);
        $builtFor = self::platformOf($header);

        if ($builtFor === null || $builtFor === $host->name()) {
            return;
        }

        throw BinaryRefusedException::of(
            BinaryFailureCode::PlatformMismatch,
            "The seampact binary '{$file}' is built for {$builtFor}; this host is {$host->name()}. It is never run.",
            'Point `extra.seampact.binary.path` at the build for this host, with its `sha256`.',
        );
    }

    /** The platform the header names, or null for a format or a machine it does not know, which the system judges. */
    public static function platformOf(string $header): ?string
    {
        [$system, $machine] = match (true) {
            str_starts_with($header, self::ELF_MAGIC) => ['Linux', self::ELF_MACHINES[substr($header, self::ELF_MACHINE_OFFSET, 2)] ?? null],
            str_starts_with($header, self::MACH_O_64_MAGIC) => ['Darwin', self::MACH_O_CPUS[substr($header, self::MACH_O_CPU_OFFSET, 4)] ?? null],
            str_starts_with($header, self::DOS_MAGIC) => ['Windows', self::peMachine($header)],
            default => [null, null],
        };

        return $system === null || $machine === null ? null : "{$system} {$machine}";
    }

    private static function peMachine(string $header): ?string
    {
        $offset = unpack('V', substr($header, self::PE_OFFSET_OFFSET, 4) . "\0\0\0\0")[1] ?? null;
        if (!is_int($offset) || substr($header, $offset, 4) !== self::PE_MAGIC) {
            return null;
        }

        return self::PE_MACHINES[substr($header, $offset + strlen(self::PE_MAGIC), 2)] ?? null;
    }
}
