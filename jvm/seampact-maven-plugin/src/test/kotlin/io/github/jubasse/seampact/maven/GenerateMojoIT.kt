package io.github.jubasse.seampact.maven

import io.github.jubasse.seampact.runner.ALLOW_LOCAL_VARIABLE
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.io.TempDir
import java.nio.file.Path
import kotlin.io.path.deleteIfExists
import kotlin.io.path.exists
import kotlin.io.path.readText
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

// The goals through a real Maven on the launched stub: what the binary writes compiles with the app and `verify` runs
// the check, an offline second run skips `generate` on its stamp, and a changed SEAMPACT_ALLOW_LOCAL runs it again.
class GenerateMojoIT {
    @TempDir
    lateinit var directory: Path

    @Test
    fun generatesCompilesSkipsOnItsStampAndChecks() {
        val app = MavenApp(directory)
        app.write("seampact.config.yaml", MavenApp.CONFIG)
        app.writePom(app.stubBinaryElement())

        val first = app.run("verify")
        assertTrue(first.succeeded, "the first build succeeds")
        assertTrue(directory.resolve("target/classes/com/example/GeneratedEndpoints.class").exists(), "the generated interface compiles")
        assertEquals(listOf("generate", "check"), launchedCommands(app))
        val buildDirectoryOption = "--build-directory ${directory.toRealPath().resolve("target")}"
        assertTrue(app.stub.launchedRuns().last().endsWith(buildDirectoryOption), "the check is told the build directory")

        app.stub.marker.deleteIfExists()
        val second = app.run("-o", "compile")
        assertTrue(second.succeeded, "the offline second build succeeds")
        assertTrue("nothing to generate" in second.output, "the second run skips on its stamp")
        assertEquals(emptyList(), app.stub.launchedRuns(), "a skipped run asks the binary for the layout only")

        val changed = app.run("-o", "compile", extraEnvironment = mapOf(ALLOW_LOCAL_VARIABLE to "false"))
        assertTrue(changed.succeeded, changed.output)
        assertEquals(listOf("generate"), launchedCommands(app), "SEAMPACT_ALLOW_LOCAL is part of the stamp")
    }

    // `frameworkDocs: off` puts the generated properties file on the classpath, not the generated sources.
    @Test
    fun putsTheFrameworkDocsFileOnTheClasspath() {
        val app = MavenApp(directory)
        app.stub.writeGenerated("${MavenApp.OUT_DIRECTORY}/server/seampact-tasks.properties", "springdoc.api-docs.enabled=false")
        app.write("seampact.config.yaml", MavenApp.CONFIG)
        app.writePom(app.stubBinaryElement())

        val run = app.run("process-resources")
        assertTrue(run.succeeded, "the build succeeds")

        val properties = directory.resolve("target/classes/seampact-tasks.properties")
        assertTrue(properties.exists(), "the properties file is a resource")
        assertTrue("springdoc.api-docs.enabled=false" in properties.readText(), "it turns springdoc's document off")
        assertFalse(directory.resolve("target/classes/com").exists(), "the generated sources are not resources")
    }

    private fun launchedCommands(app: MavenApp): List<String> = app.stub.launchedRuns().map { it.substringBefore(' ') }
}
