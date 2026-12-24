package io.github.jubasse.seampact.gradle

import io.github.jubasse.seampact.runner.fixtures.ReferenceApp
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.io.TempDir
import java.nio.file.Files
import java.nio.file.Path
import kotlin.test.assertEquals
import kotlin.test.assertTrue

// A `maven` bundle source is resolved through the build's repositories and handed to the binary unpacked, for the
// length of the run; from a `file:` repository it is a local source, refused under `allowLocal: false` (ADR 0011).
class MavenBundleSourceTest {
    @TempDir
    lateinit var directory: Path

    @Test
    fun handsTheUnpackedBundleToGenerateAndCheck() {
        val app = appWithBundle(allowLocal = true)

        app.run("seampactGenerate", "seampactCheck")

        val runs = app.stub.launchedRuns()
        assertEquals(2, runs.count { "--bundle-directory contract=" in it }, runs.joinToString("\n"))
        val unpacked = runs.filter { it.startsWith("${ReferenceApp.STUB_UNPACKED_LINE} contract:") }
        assertTrue(unpacked.size == 2 && unpacked.all { it.substringAfter(':').isNotBlank() }, runs.joinToString("\n"))
        assertEquals(emptyList(), Files.list(directory.resolve("build/tmp/seampact")).use { it.toList() }, "the unpacked bundle is removed")
    }

    @Test
    fun aBundleFromAFileRepositoryIsALocalSource() {
        val app = appWithBundle(allowLocal = false)

        val refused = app.fail("seampactGenerate")

        assertTrue("bundle.source-local" in refused.output && ReferenceApp.VALID_BUNDLE_COORDINATES in refused.output, refused.output)
        assertEquals(emptyList(), app.stub.launchedRuns())
    }

    private fun appWithBundle(allowLocal: Boolean): SampleApp {
        val app = SampleApp(directory)
        ReferenceApp.publishValidBundle(directory.resolve("repository"))
        app.stub.writeLayout(mavenSources = mapOf("contract" to ReferenceApp.VALID_BUNDLE_COORDINATES), allowLocal = allowLocal)
        app.write("seampact.config.yaml", SampleApp.CONFIG)
        app.writeBuildScript("repositories { maven { url = uri(\"repository\") } }\nseampact {\n${app.stubBinaryBlock()}\n}")

        return app
    }
}
