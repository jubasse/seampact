package io.github.jubasse.seampact.runner.binary

import java.nio.file.Files
import java.nio.file.Path
import kotlin.test.AfterTest
import kotlin.test.BeforeTest
import kotlin.test.Test
import kotlin.test.assertEquals
import java.nio.file.attribute.PosixFilePermissions
import io.github.jubasse.seampact.runner.fixtures.writeReleaseArtefact
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import com.sun.security.auth.module.UnixSystem
import org.junit.jupiter.api.Assumptions.assumeTrue
import org.junit.jupiter.api.condition.DisabledOnOs
import org.junit.jupiter.api.condition.OS

// A binary is never started unless its SHA-256 is the pin: a stub executable that writes a marker file proves it.
// The pins read from the release manifest and the embedded properties, and an override without a hash is refused.
class BinaryPinTest {
    private lateinit var work: Path
    private lateinit var marker: Path
    private lateinit var stub: Path

    private val linuxHost = HostPlatform("Linux", "amd64")

    @BeforeTest
    fun writeTheStub() {
        work = Files.createTempDirectory("seampact-binary-pin-")
        marker = work.resolve("started")
        stub = work.resolve("stub")
        Files.writeString(stub, "#!/bin/sh\n/usr/bin/touch '$marker'\nexit 1\n")
        stub.toFile().setExecutable(true)
    }

    @AfterTest
    fun removeTheWork() {
        work.toFile().deleteRecursively()
    }

    @Test
    @DisabledOnOs(OS.WINDOWS)
    fun aBinaryWithAnotherHashIsNeverStarted() {
        val wrongPin = BinaryPin.LocalFile(stub, "0".repeat(64))

        val install = install(stub, wrongPin, work.resolve("cache"))

        check(install is BinaryInstall.Refused)
        assertEquals(BinaryFailureCode.HASH_MISMATCH, install.failure.code)
        assertTrue(BinaryInstaller.sha256Of(stub) in install.failure.message, install.failure.message)
        assertFalse(Files.exists(marker))
    }

    @Test
    @DisabledOnOs(OS.WINDOWS)
    fun aBinaryWithItsHashIsStarted() {
        val pin = BinaryPin.LocalFile(stub, BinaryInstaller.sha256Of(stub))
        val install = install(stub, pin, work.resolve("cache"))
        check(install is BinaryInstall.Installed)

        val result = start(install.binary)

        assertTrue(Files.exists(marker))
        assertEquals(BinaryRun.Exited(1), result)
    }

    @Test
    @DisabledOnOs(OS.WINDOWS)
    fun aReleaseArtefactIsUnpackedAndTheBinaryItHoldsIsInstalledAndStarted() {
        val artefact = writeReleaseArtefact(stub, work.resolve("stub.exe.gz"))

        val install = install(artefact, releasePin(BinaryInstaller.sha256Of(stub)), work.resolve("cache"))

        check(install is BinaryInstall.Installed) { "$install" }
        assertEquals(Files.readString(stub), Files.readString(install.binary.path))
        assertEquals(BinaryRun.Exited(1), start(install.binary))
    }

    @Test
    fun aCorruptOrCutReleaseArtefactIsNamedAndNothingIsInstalled() {
        val whole = Files.readAllBytes(writeReleaseArtefact(stub, work.resolve("whole.exe.gz")))
        val damaged = mapOf(
            "not-gzip" to Files.readAllBytes(stub),
            "corrupt-data" to whole.copyOf().also { it[GZIP_HEADER_BYTES] = RESERVED_DEFLATE_BLOCK },
            "corrupt-checksum" to whole.copyOf().also { it[it.size - GZIP_TRAILER_BYTES]++ },
            "cut-data" to whole.copyOf(whole.size / 2),
            "cut-checksum" to whole.copyOf(whole.size - 1),
            "empty" to ByteArray(0),
        )

        for ((damage, bytes) in damaged) {
            val artefact = Files.write(work.resolve("$damage.exe.gz"), bytes)

            val install = install(artefact, releasePin(BinaryInstaller.sha256Of(stub)), work.resolve("cache"))

            val failure = (install as BinaryInstall.Refused).failure
            assertEquals(BinaryFailureCode.FETCH_FAILED, failure.code, damage)
            assertTrue("'$artefact' cannot be unpacked" in failure.message, failure.message)
            assertFalse(Files.exists(work.resolve("cache")), damage)
        }
    }

    @Test
    fun theBinaryOfAReleaseArtefactIsCheckedForItsPlatform() {
        val macBinary = Files.write(work.resolve("mac"), byteArrayOf(-49, -6, -19, -2, 12, 0, 0, 1))
        val artefact = writeReleaseArtefact(macBinary, work.resolve("mac.exe.gz"))

        val install = BinaryInstaller.install(artefact, releasePin(BinaryInstaller.sha256Of(macBinary)), work.resolve("cache"), TEST_CACHE_SETTING, linuxHost)

        assertEquals(BinaryFailureCode.PLATFORM_MISMATCH, (install as BinaryInstall.Refused).failure.code)
    }

    @Test
    @DisabledOnOs(OS.WINDOWS)
    fun aBinaryChangedAfterItsInstallIsNotStarted() {
        val pin = BinaryPin.LocalFile(stub, BinaryInstaller.sha256Of(stub))
        val install = install(stub, pin, work.resolve("cache"))
        check(install is BinaryInstall.Installed)
        Files.writeString(install.binary.path, "#!/bin/sh\n/usr/bin/touch '$marker'\nexit 4\n")

        val result = start(install.binary)

        assertEquals(BinaryFailureCode.HASH_MISMATCH, (result as BinaryRun.Refused).failure.code)
        assertFalse(Files.exists(marker))
    }

    @Test
    @DisabledOnOs(OS.WINDOWS)
    fun aCacheEntryThatIsALinkIsRefused() {
        val sha256 = BinaryInstaller.sha256Of(stub)
        val entry = Files.createDirectories(work.resolve("cache").resolve(sha256))
        Files.createSymbolicLink(entry.resolve("seampact"), stub)

        val install = install(stub, BinaryPin.LocalFile(stub, sha256), work.resolve("cache"))

        assertEquals(BinaryFailureCode.CACHE_UNSAFE, (install as BinaryInstall.Refused).failure.code)
    }

    @Test
    @DisabledOnOs(OS.WINDOWS)
    fun aCacheEntryOtherUsersMayWriteIsRefusedAndANewOneIsOwnerOnly() {
        val sha256 = BinaryInstaller.sha256Of(stub)
        val install = install(stub, BinaryPin.LocalFile(stub, sha256), work.resolve("cache"))
        check(install is BinaryInstall.Installed)
        val entry = install.binary.path.parent
        assertEquals("rwx------", PosixFilePermissions.toString(Files.getPosixFilePermissions(entry)))

        Files.setPosixFilePermissions(entry, PosixFilePermissions.fromString("rwxrwxrwx"))
        val again = install(stub, BinaryPin.LocalFile(stub, sha256), work.resolve("cache"))

        assertEquals(BinaryFailureCode.CACHE_UNSAFE, (again as BinaryInstall.Refused).failure.code)
    }

    @Test
    @DisabledOnOs(OS.WINDOWS)
    fun anInstalledBinaryIsOwnerOnlyWhateverTheUmaskAndIsReusedByTheNextBuild() {
        val pin = BinaryPin.LocalFile(stub, BinaryInstaller.sha256Of(stub))

        val first = install(stub, pin, work.resolve("cache"))
        val second = install(stub, pin, work.resolve("cache"))

        check(first is BinaryInstall.Installed)
        assertEquals("rwx------", PosixFilePermissions.toString(Files.getPosixFilePermissions(first.binary.path)))
        assertTrue(second is BinaryInstall.Installed, "$second")
    }

    @Test
    @DisabledOnOs(OS.WINDOWS)
    fun theCacheRootAndEachDirectoryTheRunnerCreatesAreOwnerOnlyWhateverTheUmask() {
        val cacheRoot = work.resolve("home").resolve("caches").resolve("binaries")
        val install = install(stub, BinaryPin.LocalFile(stub, BinaryInstaller.sha256Of(stub)), cacheRoot)

        check(install is BinaryInstall.Installed) { "$install" }
        for (directory in listOf(work.resolve("home"), work.resolve("home/caches"), cacheRoot, install.binary.path.parent)) {
            assertEquals("rwx------", PosixFilePermissions.toString(Files.getPosixFilePermissions(directory)), "$directory")
        }
    }

    @Test
    @DisabledOnOs(OS.WINDOWS)
    fun aCacheRootOthersMayWriteIsRefusedNamingChmod() {
        val cacheRoot = Files.createDirectory(work.resolve("shared-cache"))
        Files.setPosixFilePermissions(cacheRoot, PosixFilePermissions.fromString("rwxr-xrwx"))

        val install = install(stub, BinaryPin.LocalFile(stub, BinaryInstaller.sha256Of(stub)), cacheRoot)

        val failure = (install as BinaryInstall.Refused).failure
        assertEquals(BinaryFailureCode.CACHE_UNSAFE, failure.code)
        assertTrue(failure.message.contains("chmod 700"), failure.message)
    }

    @Test
    @DisabledOnOs(OS.WINDOWS)
    fun aCacheOpenedToOthersAfterTheInstallIsCheckedRightBeforeTheStart() {
        val install = install(stub, BinaryPin.LocalFile(stub, BinaryInstaller.sha256Of(stub)), work.resolve("cache"))
        check(install is BinaryInstall.Installed)
        Files.setPosixFilePermissions(install.binary.path.parent, PosixFilePermissions.fromString("rwxrwxrwx"))

        val result = start(install.binary)

        assertEquals(BinaryFailureCode.CACHE_UNSAFE, (result as BinaryRun.Refused).failure.code)
        assertFalse(Files.exists(marker))
    }

    @Test
    @DisabledOnOs(OS.WINDOWS)
    fun aDirectoryOthersMayWriteAboveTheCacheIsRefused() {
        val open = Files.createDirectory(work.resolve("open"))
        Files.setPosixFilePermissions(open, PosixFilePermissions.fromString("rwxrwxrwx"))

        val install = install(stub, BinaryPin.LocalFile(stub, BinaryInstaller.sha256Of(stub)), open.resolve("cache"))

        val failure = (install as BinaryInstall.Refused).failure
        assertEquals(BinaryFailureCode.CACHE_UNSAFE, failure.code)
        assertTrue(open.toRealPath().toString() in failure.message, failure.message)
    }

    @Test
    fun aRelativeCacheDirectoryIsRefusedNamingItsSetting() {
        val install = install(stub, BinaryPin.LocalFile(stub, BinaryInstaller.sha256Of(stub)), Path.of("relative-cache"))

        val failure = (install as BinaryInstall.Refused).failure
        assertEquals(BinaryFailureCode.CACHE_UNAVAILABLE, failure.code)
        assertTrue(failure.fix.contains(TEST_CACHE_SETTING), failure.fix)
        assertFalse(Files.exists(Path.of("relative-cache")))
    }

    @Test
    @DisabledOnOs(OS.WINDOWS)
    fun aLinkOnTheWayToTheCacheIsResolvedOnceAndOnlyTheRealPathIsRun() {
        val privateHome = Files.createDirectory(work.resolve("private-home"))
        val open = Files.createDirectory(work.resolve("open"))
        Files.setPosixFilePermissions(open, PosixFilePermissions.fromString("rwxrwxrwx"))
        val linkedHome = Files.createSymbolicLink(open.resolve("gradle-home"), privateHome)

        val install = install(stub, BinaryPin.LocalFile(stub, BinaryInstaller.sha256Of(stub)), linkedHome.resolve("caches/binaries"))

        check(install is BinaryInstall.Installed) { "$install" }
        assertEquals(privateHome.toRealPath().resolve("caches/binaries"), install.binary.path.parent.parent)
    }

    @Test
    @DisabledOnOs(OS.WINDOWS)
    fun aGroupWritableTreeAboveTheCacheIsAcceptedWhenItsGroupIsTheProcessGroup() {
        val project = groupWritableTree(UnixSystem().gid)

        val install = install(stub, BinaryPin.LocalFile(stub, BinaryInstaller.sha256Of(stub)), project.resolve("cache"))

        assertTrue(install is BinaryInstall.Installed, "$install")
    }

    @Test
    @DisabledOnOs(OS.WINDOWS)
    fun aGroupWritableDirectoryAboveTheCacheIsRefusedWhenItsGroupIsAnother() {
        val process = UnixSystem()
        val otherGroup = process.groups.firstOrNull { it != process.gid }
        assumeTrue(otherGroup != null, "the user has no supplementary group to give the directory")
        val project = groupWritableTree(otherGroup!!)

        val install = install(stub, BinaryPin.LocalFile(stub, BinaryInstaller.sha256Of(stub)), project.resolve("cache"))

        val failure = (install as BinaryInstall.Refused).failure
        assertEquals(BinaryFailureCode.CACHE_UNSAFE, failure.code)
        assertTrue(project.toRealPath().toString() in failure.message, failure.message)
        assertTrue(failure.message.contains("chmod g-w"), failure.message)
    }

    @Test
    @DisabledOnOs(OS.WINDOWS)
    fun aCacheRootItsGroupMayWriteIsRefusedNamingChmod700EvenForTheProcessGroup() {
        val cacheRoot = Files.createDirectory(work.resolve("group-cache"))
        Files.setAttribute(cacheRoot, UNIX_GID, UnixSystem().gid.toInt())
        Files.setPosixFilePermissions(cacheRoot, PosixFilePermissions.fromString("rwxrwxr-x"))

        val install = install(stub, BinaryPin.LocalFile(stub, BinaryInstaller.sha256Of(stub)), cacheRoot)

        val failure = (install as BinaryInstall.Refused).failure
        assertEquals(BinaryFailureCode.CACHE_UNSAFE, failure.code)
        assertTrue(failure.message.contains("chmod 700"), failure.message)
    }

    @Test
    @DisabledOnOs(OS.WINDOWS)
    fun aChangedSourceIsRefusedEvenWhenTheCacheHoldsThePinnedCopy() {
        val pin = BinaryPin.LocalFile(stub, BinaryInstaller.sha256Of(stub))
        check(install(stub, pin, work.resolve("cache")) is BinaryInstall.Installed)
        Files.writeString(stub, "#!/bin/sh\nexit 5\n")

        val again = install(stub, pin, work.resolve("cache"))

        assertEquals(BinaryFailureCode.HASH_MISMATCH, (again as BinaryInstall.Refused).failure.code)
    }

    @Test
    @DisabledOnOs(OS.WINDOWS)
    fun theProfileIsReadByItsRealPath() {
        val profile = Files.createDirectory(work.resolve("profile"))
        val junction = Files.createSymbolicLink(work.resolve("profile-link"), profile)

        assertEquals(profile.toRealPath(), BinaryCache.profileDirectory(junction.toString()))
        assertEquals(null, BinaryCache.profileDirectory(null))
    }

    // Two group-writable directories (umask 002) of group [groupId], the second being the cache root's parent.
    private fun groupWritableTree(groupId: Long): Path {
        val team = Files.createDirectory(work.resolve("team"))
        val project = Files.createDirectory(team.resolve("project"))
        for (directory in listOf(team, project)) {
            Files.setAttribute(directory, UNIX_GID, groupId.toInt())
            Files.setPosixFilePermissions(directory, PosixFilePermissions.fromString("rwxrwxr-x"))
        }

        return project
    }

    private fun releasePin(sha256: String) = BinaryPin.Artifact(BinaryPlatform.LINUX_X64, "1.2.3", sha256)

    private fun install(binary: Path, pin: BinaryPin, cacheRoot: Path): BinaryInstall =
        BinaryInstaller.install(binary, pin, cacheRoot, TEST_CACHE_SETTING)

    private companion object {
        const val TEST_CACHE_SETTING = "the test cache setting"
        const val UNIX_GID = "unix:gid"

        // A gzip file as Java writes it: a ten byte header, the deflated data, then the checksum and the length.
        const val GZIP_HEADER_BYTES = 10
        const val GZIP_TRAILER_BYTES = 8
        const val RESERVED_DEFLATE_BLOCK: Byte = 7
    }

    @Test
    fun theManifestGivesThePinsAndTheirPropertiesRoundTrip() {
        val sums = BinaryPlatform.entries.mapIndexed { index, platform -> "${index.toString().repeat(64)}  ${platform.assetName}" }
            .joinToString("\n", postfix = "\n")

        val pins = (BinaryPins.fromSha256Sums("1.2.3", sums) as BinaryPinsRead.Read).pins

        assertEquals("1".repeat(64), pins.sha256ByPlatform.getValue(BinaryPlatform.LINUX_ARM64))
        assertEquals(BinaryPinsRead.Read(pins), BinaryPins.readProperties(pins.toProperties()))
    }

    @Test
    fun aDevelopmentPinIsRefusedByName() {
        val sums = BinaryPlatform.entries.joinToString("\n", postfix = "\n") { "${"a".repeat(64)}  ${it.assetName}" }
        val development = (BinaryPins.fromSha256Sums("0.0.0", sums) as BinaryPinsRead.Read).pins

        val read = BinaryPins.readProperties(development.toProperties())

        val failure = (read as BinaryPinsRead.Refused).failure
        assertEquals(BinaryFailureCode.PIN_INVALID, failure.code)
        assertTrue("pins version 0.0.0, a development pin" in failure.message, failure.message)
    }

    @Test
    fun aManifestMissingABinaryIsRefused() {
        val sums = "${"a".repeat(64)}  seampact-linux-x64\n"

        val read = BinaryPins.fromSha256Sums("1.2.3", sums)

        assertEquals(BinaryFailureCode.PIN_MISSING, (read as BinaryPinsRead.Refused).failure.code)
    }

    @Test
    fun aManifestListingABinaryTwiceIsRefused() {
        val sums = BinaryPlatform.entries.joinToString("\n", postfix = "\n") { "${"a".repeat(64)}  ${it.assetName}" } +
            "${"b".repeat(64)}  seampact-linux-x64\n"

        val read = BinaryPins.fromSha256Sums("1.2.3", sums)

        assertEquals(BinaryFailureCode.PIN_INVALID, (read as BinaryPinsRead.Refused).failure.code)
    }

    @Test
    fun overridesWithoutAHashAreRefused() {
        val embedded = BinaryPins("1.0.0", BinaryPlatform.entries.associateWith { "e".repeat(64) })

        val path = BinaryPinning.pin(embedded, BinaryOverride.LocalPath(stub, null), linuxHost)
        val version = BinaryPinning.pin(embedded, BinaryOverride.Version("2.0.0", emptyMap()), linuxHost)

        assertEquals(BinaryFailureCode.PIN_MISSING, (path as BinaryPinResolution.Refused).failure.code)
        assertEquals(BinaryFailureCode.PIN_MISSING, (version as BinaryPinResolution.Refused).failure.code)
    }

    @Test
    fun theHostPicksTheArtefactOfThePins() {
        val embedded = BinaryPins("1.0.0", BinaryPlatform.entries.associateWith { it.ordinal.toString().repeat(64) })

        val pinned = BinaryPinning.pin(embedded, null, linuxHost) as BinaryPinResolution.Pinned
        val otherHost = BinaryPinning.pin(embedded, null, HostPlatform("FreeBSD", "amd64"))
        val ownBuild = BinaryPinning.pin(embedded, BinaryOverride.LocalPath(stub, "f".repeat(64)), HostPlatform("FreeBSD", "amd64"))

        assertEquals(BinaryPin.Artifact(BinaryPlatform.LINUX_X64, "1.0.0", "0".repeat(64)), pinned.pin)
        assertEquals("io.github.jubasse.seampact:seampact-compiler:1.0.0:linux-x86_64@exe.gz", (pinned.pin as BinaryPin.Artifact).coordinates)
        assertEquals(BinaryFailureCode.PLATFORM_UNSUPPORTED, (otherHost as BinaryPinResolution.Refused).failure.code)
        assertEquals(BinaryPin.LocalFile(stub, "f".repeat(64)), (ownBuild as BinaryPinResolution.Pinned).pin)
    }

    @Test
    fun aPluginWithoutEmbeddedPinsRunsOnlyAnOverride() {
        val unpinned = BinaryPinning.pin(null, null, linuxHost)
        val ownBuild = BinaryPinning.pin(null, BinaryOverride.LocalPath(stub, "f".repeat(64)), linuxHost)

        assertEquals(BinaryFailureCode.PIN_MISSING, (unpinned as BinaryPinResolution.Refused).failure.code)
        assertEquals(BinaryPin.LocalFile(stub, "f".repeat(64)), (ownBuild as BinaryPinResolution.Pinned).pin)
    }

    private fun start(binary: VerifiedBinary): BinaryRun = BinaryRunner.run(binary, emptyList(), work, System.getenv(), silent)

    private val silent = object : BinaryOutput {
        override fun standardOutput(line: String) = Unit

        override fun standardError(line: String) = Unit
    }
}
