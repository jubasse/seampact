<?php

declare(strict_types=1);

namespace Seampact\Compiler\Tests\Binary;

use PHPUnit\Framework\Attributes\DataProvider;
use PHPUnit\Framework\TestCase;
use Seampact\Compiler\Binary\BinaryFailureCode;
use Seampact\Compiler\Binary\BinaryFormat;
use Seampact\Compiler\Binary\BinaryRefusedException;
use Seampact\Compiler\Binary\HostPlatform;
use Seampact\Compiler\Tests\Support\TemporaryDirectory;

/** The hosts the binary is released for, and the platform a local binary's header names. */
final class PlatformTest extends TestCase
{
    /** @return array<string, array{string, string, ?string}> */
    public static function hosts(): array
    {
        return [
            'linux x86_64' => ['Linux', 'x86_64', 'seampact-linux-x64'],
            'linux aarch64' => ['Linux', 'aarch64', 'seampact-linux-arm64'],
            'darwin x86_64' => ['Darwin', 'x86_64', 'seampact-darwin-x64'],
            'darwin arm64' => ['Darwin', 'arm64', 'seampact-darwin-arm64'],
            'windows AMD64' => ['Windows', 'AMD64', 'seampact-win32-x64.exe'],
            'linux armv7l' => ['Linux', 'armv7l', null],
            'linux i686' => ['Linux', 'i686', null],
            'windows ARM64' => ['Windows', 'ARM64', null],
            'bsd amd64' => ['BSD', 'amd64', null],
        ];
    }

    #[DataProvider('hosts')]
    public function testMapsTheHostToItsAssetOrRefusesItByName(string $osFamily, string $machine, ?string $asset): void
    {
        $host = new HostPlatform($osFamily, $machine);

        if ($asset !== null) {
            self::assertSame($asset, $host->assetName());

            return;
        }

        try {
            $host->assetName();
            self::fail("{$host->name()} has no release asset.");
        } catch (BinaryRefusedException $refused) {
            self::assertSame(BinaryFailureCode::PlatformUnsupported, $refused->failure->code);
            self::assertStringContainsString("{$osFamily} {$machine}", $refused->failure->message);
            self::assertStringContainsString('extra.seampact.binary.path', $refused->failure->fix);
        }
    }

    /** @return array<string, array{string, ?string}> */
    public static function headers(): array
    {
        $elf = static fn (string $machine): string => "\x7fELF" . str_repeat("\0", 14) . $machine . "\0\0";
        $pe = static fn (string $machine): string => str_pad('MZ', 0x3c, "\0") . "\x80\0\0\0" . str_repeat("\0", 0x40) . "PE\0\0" . $machine;

        return [
            'ELF x86_64' => [$elf("\x3e\0"), 'Linux x86_64'],
            'ELF aarch64' => [$elf("\xb7\0"), 'Linux aarch64'],
            'ELF of another machine' => [$elf("\xf3\0"), null],
            'Mach-O x86_64' => ["\xcf\xfa\xed\xfe\x07\0\0\x01", 'Darwin x86_64'],
            'Mach-O arm64' => ["\xcf\xfa\xed\xfe\x0c\0\0\x01", 'Darwin arm64'],
            'PE AMD64' => [$pe("\x64\x86"), 'Windows AMD64'],
            'PE ARM64' => [$pe("\x64\xaa"), 'Windows ARM64'],
            'a truncated PE' => ['MZ', null],
            'a script' => ["#!/bin/sh\n", null],
            'an empty file' => ['', null],
        ];
    }

    #[DataProvider('headers')]
    public function testReadsThePlatformOfAnExecutable(string $header, ?string $platform): void
    {
        self::assertSame($platform, BinaryFormat::platformOf($header));
    }

    public function testRefusesABinaryOfAnotherPlatformNamingBoth(): void
    {
        $directory = TemporaryDirectory::create('seampact-platform-');

        try {
            $file = TemporaryDirectory::write($directory, 'seampact', "\xcf\xfa\xed\xfe\x0c\0\0\x01");
            BinaryFormat::refuseOtherPlatform($file, new HostPlatform('Darwin', 'arm64'));
            $this->expectException(BinaryRefusedException::class);
            $this->expectExceptionMessage('is built for Darwin arm64; this host is Linux x86_64. It is never run. Fix: Point');
            BinaryFormat::refuseOtherPlatform($file, new HostPlatform('Linux', 'x86_64'));
        } finally {
            TemporaryDirectory::remove($directory);
        }
    }
}
