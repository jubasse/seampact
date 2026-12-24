package io.github.jubasse.seampact.runner.binary

import java.io.EOFException
import java.io.IOException
import java.io.InputStream
import java.nio.file.Files
import java.nio.file.LinkOption
import java.nio.file.Path
import java.nio.file.StandardCopyOption
import java.nio.file.StandardOpenOption
import java.nio.file.attribute.PosixFilePermissions
import java.security.DigestInputStream
import java.security.MessageDigest
import java.util.HexFormat
import java.util.zip.GZIPInputStream
import java.util.zip.ZipException

/**
 * A binary whose bytes matched its pin when it was copied into the private cache under [cacheRoot], the real path of
 * the cache root: the only binary [BinaryRunner] starts, after checking the cache and the hash again.
 */
public class VerifiedBinary internal constructor(
    public val path: Path,
    public val sha256: String,
    internal val cacheRoot: Path,
)

/** The outcome of [BinaryInstaller.install]. */
public sealed interface BinaryInstall {
    public data class Installed(val binary: VerifiedBinary) : BinaryInstall

    public data class Refused(val failure: BinaryFailure) : BinaryInstall
}

/**
 * Installs a resolved binary for use (ADR 0010, "The JVM channels", Cache). A release artefact is the gzipped binary
 * and is unpacked as it is read; a `path` override is the binary itself. The pin, the platform check and the cached
 * copy are all of the binary's own bytes, and a damaged artefact is refused (`binary.fetch-failed`). One whose SHA-256
 * differs from the pin is refused (`binary.hash-mismatch`, naming both), then one built for another platform
 * (`binary.platform-mismatch`); what passes is copied into `<cache root>/<sha256>/`, the only copy that runs. A
 * resolved artefact and a `path` override are copied alike, so a file someone else may change is never started. The
 * source is hashed before the cache is looked at, so a warm cache never hides a changed source. A relative cache
 * directory is refused (`binary.cache-unavailable`, naming the setting it comes from). The cache root and each
 * directory the runner creates are owner-only whatever the umask; the cache root is then resolved to its real path
 * once, and only that path is checked and run, so a link on the way cannot be swapped between the check and the start;
 * an unsafe cache entry is refused (`binary.cache-unsafe`, [BinaryCache]).
 */
public object BinaryInstaller {
    private const val BINARY_NAME = "seampact"
    private const val WINDOWS_SUFFIX = ".exe"
    private const val TEMPORARY_SUFFIX = ".partial"
    private const val COPY_BUFFER_BYTES = 1024 * 1024
    private const val POSIX_VIEW = "posix"
    private const val SHA_256 = "SHA-256"
    private val OWNER_ONLY_EXECUTABLE = PosixFilePermissions.fromString("rwx------")

    /** @param cacheDirectorySetting the setting [cacheDirectory] comes from, which a refusal names */
    public fun install(resolved: Path, pin: BinaryPin, cacheDirectory: Path, cacheDirectorySetting: String, host: HostPlatform = HostPlatform.current()): BinaryInstall {
        if (!cacheDirectory.isAbsolute) return BinaryInstall.Refused(cacheUnavailable(cacheDirectory, cacheDirectorySetting))

        // Absolute before any check, so the hash and the copy read one file.
        val source = resolved.toAbsolutePath()
        val resolvedSha256 = try {
            readBinary(source, pin, ::hashOf)
        } catch (error: ZipException) {
            return BinaryInstall.Refused(notUnpackable(source, error))
        } catch (error: EOFException) {
            return BinaryInstall.Refused(notUnpackable(source, error))
        } catch (error: IOException) {
            return BinaryInstall.Refused(unreadable(source, error))
        }
        if (resolvedSha256 != pin.sha256) return BinaryInstall.Refused(hashMismatch(source, pin.sha256, resolvedSha256))

        val builtFor = readBinary(source, pin, BinaryFormat::platformOf)
        if (builtFor != null && builtFor != host.name) return BinaryInstall.Refused(platformMismatch(source, builtFor, host))

        BinaryCache.createPrivateDirectories(cacheDirectory.normalize().resolve(pin.sha256))
        val cacheRoot = cacheDirectory.toRealPath()
        val directory = cacheRoot.resolve(pin.sha256)
        val installed = directory.resolve(binaryFileName())
        val unsafeEntry = BinaryCache.unsafeEntry(installed, cacheRoot)
        if (unsafeEntry != null) return BinaryInstall.Refused(unsafeEntry)

        val verified = VerifiedBinary(installed, pin.sha256, cacheRoot)
        if (isInstalled(installed, pin.sha256)) return BinaryInstall.Installed(verified)

        val partial = createOwnerOnlyFile(directory)
        try {
            // Hashed as it streams: a file changed during the copy is caught here.
            val copiedSha256 = readBinary(source, pin) { binary -> copyHashing(binary, partial) }
            if (copiedSha256 != pin.sha256) return BinaryInstall.Refused(hashMismatch(source, pin.sha256, copiedSha256))
            makeExecutable(partial)

            moveIntoPlace(partial, installed, pin.sha256)
        } finally {
            Files.deleteIfExists(partial)
        }

        return BinaryInstall.Installed(verified)
    }

    private fun isInstalled(installed: Path, sha256: String): Boolean =
        Files.isRegularFile(installed, LinkOption.NOFOLLOW_LINKS) && Files.isExecutable(installed) && sha256Of(installed) == sha256

    private fun <T> readBinary(source: Path, pin: BinaryPin, read: (InputStream) -> T): T =
        Files.newInputStream(source).use { file ->
            when (pin) {
                is BinaryPin.Artifact -> GZIPInputStream(file).use(read)
                is BinaryPin.LocalFile -> read(file)
            }
        }

    private fun createOwnerOnlyFile(directory: Path): Path {
        if (!supportsPosix(directory)) return Files.createTempFile(directory, BINARY_NAME, TEMPORARY_SUFFIX)

        val partial = Files.createTempFile(directory, BINARY_NAME, TEMPORARY_SUFFIX, PosixFilePermissions.asFileAttribute(OWNER_ONLY_EXECUTABLE))
        // The creation mode goes through the umask, so the owner-only modes are set after it.
        Files.setPosixFilePermissions(partial, OWNER_ONLY_EXECUTABLE)

        return partial
    }

    private fun copyHashing(binary: InputStream, target: Path): String {
        val digest = MessageDigest.getInstance(SHA_256)
        Files.newOutputStream(target, StandardOpenOption.TRUNCATE_EXISTING).use { output ->
            DigestInputStream(binary, digest).transferTo(output)
        }

        return HexFormat.of().formatHex(digest.digest())
    }

    private fun makeExecutable(file: Path) {
        if (supportsPosix(file)) return

        check(file.toFile().setExecutable(true)) { "binary: '$file' could not be made executable." }
    }

    // Another build may have installed the same binary meanwhile, and Windows refuses to replace a running `.exe`:
    // an entry already there with the right hash counts as success.
    private fun moveIntoPlace(partial: Path, installed: Path, sha256: String) {
        try {
            Files.move(partial, installed, StandardCopyOption.REPLACE_EXISTING, StandardCopyOption.ATOMIC_MOVE)
        } catch (moveFailed: IOException) {
            if (!isInstalled(installed, sha256)) throw moveFailed
        }
    }

    private fun supportsPosix(path: Path): Boolean = POSIX_VIEW in path.fileSystem.supportedFileAttributeViews()

    private fun binaryFileName(): String = if (BinaryCache.isWindows()) BINARY_NAME + WINDOWS_SUFFIX else BINARY_NAME

    private fun cacheUnavailable(cacheDirectory: Path, setting: String): BinaryFailure = BinaryFailure(
        code = BinaryFailureCode.CACHE_UNAVAILABLE,
        message = "The binary cache directory '$cacheDirectory' is relative, so the working directory would decide " +
            "where the binary is copied and run. It is not run.",
        fix = "Set $setting to an absolute path.",
    )

    private fun unreadable(file: Path, error: IOException): BinaryFailure = BinaryFailure(
        BinaryFailureCode.FETCH_FAILED,
        "The seampact binary '$file' cannot be read: $error.",
        "Point the binary `path` at an existing file you can read, or resolve the artefact again.",
    )

    private fun notUnpackable(artefact: Path, error: IOException): BinaryFailure = BinaryFailure(
        BinaryFailureCode.FETCH_FAILED,
        "The seampact binary artefact '$artefact' cannot be unpacked, it is not a whole gzip file: $error.",
        "Delete that file and build again, so that the build resolves it from a repository you trust.",
    )

    private fun platformMismatch(file: Path, builtFor: String, host: HostPlatform): BinaryFailure = BinaryFailure(
        BinaryFailureCode.PLATFORM_MISMATCH,
        "The seampact binary '$file' is built for $builtFor; this host is ${host.name}. It is never run.",
        "Point the binary `path` at the build for this host, with its `sha256`.",
    )

    private fun hashMismatch(file: Path, expected: String, actual: String): BinaryFailure = BinaryFailure(
        code = BinaryFailureCode.HASH_MISMATCH,
        message = "The binary '$file' has the SHA-256 $actual; the pin is $expected. It is not run.",
        fix = "Resolve the binary again from a repository you trust; if it is your own build, pin its SHA-256.",
    )

    internal fun sha256Of(file: Path): String = Files.newInputStream(file).use(::hashOf)

    private fun hashOf(input: InputStream): String {
        val digest = MessageDigest.getInstance(SHA_256)
        val buffer = ByteArray(COPY_BUFFER_BYTES)
        while (true) {
            val read = input.read(buffer)
            if (read < 0) return HexFormat.of().formatHex(digest.digest())
            digest.update(buffer, 0, read)
        }
    }
}
