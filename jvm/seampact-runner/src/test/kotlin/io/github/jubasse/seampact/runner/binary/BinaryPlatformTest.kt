package io.github.jubasse.seampact.runner.binary

import java.nio.file.Path
import kotlin.io.path.readText
import kotlin.test.Test
import kotlin.test.assertEquals

// A host maps to the binary built for it, and a binary's header names the host it is built for.
class BinaryPlatformTest {
    @Test
    fun supportedHostsMapToTheirBinary() {
        assertEquals(BinaryPlatform.LINUX_X64, binaryOf("Linux", "amd64"))
        assertEquals(BinaryPlatform.LINUX_ARM64, binaryOf("Linux", "aarch64"))
        assertEquals(BinaryPlatform.DARWIN_X64, binaryOf("Mac OS X", "x86_64"))
        assertEquals(BinaryPlatform.DARWIN_ARM64, binaryOf("Mac OS X", "aarch64"))
        assertEquals(BinaryPlatform.WIN32_X64, binaryOf("Windows 11", "amd64"))
    }

    @Test
    fun otherHostsHaveNoBinary() {
        assertEquals(null, binaryOf("FreeBSD", "amd64"))
        assertEquals(null, binaryOf("Windows 11", "aarch64"))
        assertEquals(null, binaryOf("Linux", "riscv64"))
        assertEquals(null, binaryOf("Linux", "x86"))
    }

    @Test
    fun theHeaderNamesThePlatformAndAnUnknownFormatIsLeftToTheSystem() {
        assertEquals("Linux x86_64", BinaryFormat.platformOf(elfHeader(machine = 0x3e)))
        assertEquals("Linux aarch64", BinaryFormat.platformOf(elfHeader(machine = 0xb7)))
        assertEquals("Mac OS X aarch64", BinaryFormat.platformOf(bytes(0xcf, 0xfa, 0xed, 0xfe, 0x0c, 0, 0, 1)))
        assertEquals("Mac OS X x86_64", BinaryFormat.platformOf(bytes(0xcf, 0xfa, 0xed, 0xfe, 0x07, 0, 0, 1)))
        assertEquals(null, BinaryFormat.platformOf(elfHeader(machine = 0xf3)))
        assertEquals(null, BinaryFormat.platformOf("#!/bin/sh\n".toByteArray()))
        assertEquals(null, BinaryFormat.platformOf("MZ".toByteArray()))
        assertEquals(null, BinaryFormat.platformOf(ByteArray(0)))
    }

    @Test
    fun theAssetNamesAreTheReleaseBinaries() {
        val namesScript = Path.of(System.getProperty("seampact.repositoryRoot"), "packages/tools/binary/scripts/binary-names.mjs")
        val releaseNames = Regex("\"(seampact-[^\"]+)\"").findAll(namesScript.readText()).map { it.groupValues[1] }.toList()

        assertEquals(releaseNames.sorted(), BinaryPlatform.entries.map { it.assetName }.sorted())
    }

    private fun binaryOf(osName: String, osArch: String): BinaryPlatform? = BinaryPlatform.ofHost(HostPlatform(osName, osArch))

    private fun elfHeader(machine: Int): ByteArray = ByteArray(20).also {
        bytes(0x7f, 0x45, 0x4c, 0x46).copyInto(it)
        it[18] = machine.toByte()
    }

    private fun bytes(vararg values: Int): ByteArray = ByteArray(values.size) { values[it].toByte() }
}
