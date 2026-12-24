package io.github.jubasse.seampact.runner.bundle

import io.github.jubasse.seampact.runner.AppLayout
import java.io.IOException
import java.nio.file.Files
import java.nio.file.Path

/**
 * A bundle artefact the build resolved: its [file], and whether it came from a local repository (`mavenLocal()`, a
 * `file:` repository), which counts as a local source (ADR 0011).
 */
public data class ResolvedBundle(val file: Path, val fromLocalRepository: Boolean)

/** Resolves a bundle artefact through the build's own repositories, or throws an [IOException] naming why not. */
public fun interface BundleArtefactResolver {
    @Throws(IOException::class)
    public fun resolve(coordinates: String): ResolvedBundle
}

/** The directory of each `maven` source's bundle, or the first refusal. */
internal sealed interface MavenBundles {
    class Unpacked(val directories: Map<String, Path>) : MavenBundles

    class Refused(val source: String, val failure: BundleFailure) : MavenBundles
}

/**
 * Unpacks each `maven` bundle of [layout] under [parent], which the caller removes. The binary checks each directory
 * against the source's integrity; only the build knows where the artefact came from, so [localRefusalReason], the
 * setting that refuses local sources, is applied here.
 */
internal fun unpackMavenBundles(layout: AppLayout, localRefusalReason: String?, artefacts: BundleArtefactResolver, parent: Path): MavenBundles {
    val directories = mutableMapOf<String, Path>()

    for ((source, coordinates) in layout.mavenSources) {
        when (val unpacked = unpackBundle(coordinates, localRefusalReason, artefacts, parent)) {
            is BundleArchiveExtraction.Extracted -> directories[source] = unpacked.directory
            // The archive reader stops at a tarball's first problem.
            is BundleArchiveExtraction.Refused -> return MavenBundles.Refused(source, unpacked.failures.first())
        }
    }

    return MavenBundles.Unpacked(directories)
}

private fun unpackBundle(coordinates: String, localRefusalReason: String?, artefacts: BundleArtefactResolver, parent: Path): BundleArchiveExtraction {
    val tarball = try {
        val artefact = artefacts.resolve(coordinates)
        if (artefact.fromLocalRepository && localRefusalReason != null) return refused(localArtefact(coordinates, artefact, localRefusalReason))

        val size = Files.size(artefact.file)
        if (size > BUNDLE_ARCHIVE_BYTES_MAX) return refused(archiveTooLarge(size))

        Files.readAllBytes(artefact.file)
    } catch (error: IOException) {
        return refused(artefactUnreadable(coordinates, error))
    }

    return BundleTarball.extract(tarball, parent)
}

private fun refused(failure: BundleFailure) = BundleArchiveExtraction.Refused(listOf(failure))

private fun localArtefact(coordinates: String, artefact: ResolvedBundle, reason: String) = BundleFailure(
    BundleFailureCode.SOURCE_LOCAL,
    "The Maven artefact $coordinates resolved from a local repository (${artefact.file}), and local sources are refused here ($reason).",
    "Resolve the artefact from a shared repository: remove `mavenLocal()` or the `file:` repository from the build's repositories for this build.",
    coordinates,
)

private fun artefactUnreadable(coordinates: String, error: IOException) = BundleFailure(
    BundleFailureCode.ARTEFACT_UNREADABLE,
    "The Maven artefact $coordinates cannot be resolved or read: ${error.message ?: error.javaClass.simpleName}.",
    "Check that the build's repositories hold the artefact and that it is the bundle tarball, then run again.",
    coordinates,
)
