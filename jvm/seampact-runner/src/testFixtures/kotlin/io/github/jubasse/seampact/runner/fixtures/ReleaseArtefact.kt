package io.github.jubasse.seampact.runner.fixtures

import java.nio.file.Files
import java.nio.file.Path
import java.util.zip.GZIPOutputStream

/** Writes at [artefact] the [binary] as a release publishes it, gzipped, and gives [artefact] back. */
public fun writeReleaseArtefact(binary: Path, artefact: Path): Path {
    GZIPOutputStream(Files.newOutputStream(artefact)).use { Files.copy(binary, it) }

    return artefact
}
