package io.github.jubasse.seampact.gradle

import io.github.jubasse.seampact.runner.fixtures.ReferenceApp
import org.gradle.testkit.runner.TaskOutcome
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.io.TempDir
import java.nio.file.Path
import kotlin.io.path.writeText
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

// `seampactCheck` is the binary's `check`, told the build directory, whose files are never committed: it runs in
// `check`, before a generate of the same build, and its refusal fails the build.
class GeneratedDriftTest {
    @TempDir
    lateinit var directory: Path

    private val cached = arrayOf("--build-cache", "--configuration-cache")

    @Test
    fun checkAloneIsToldTheBuildDirectory() {
        val app = SampleApp(directory)
        app.writeFileConfigApp()

        val built = app.run("clean", "build", *cached)

        assertEquals(TaskOutcome.SUCCESS, built.task(":seampactCheck")?.outcome)
        val runs = app.stub.launchedRuns().associateBy { it.substringBefore(' ') }
        val buildDirectoryOption = "--build-directory ${directory.toRealPath().resolve("build")}"
        assertTrue(buildDirectoryOption in runs.getValue("check"), runs.getValue("check"))
        assertFalse("--build-directory" in runs.getValue("generate"), runs.getValue("generate"))
    }

    @Test
    fun checkRunsBeforeAGenerateOfTheSameBuild() {
        val app = SampleApp(directory)
        app.writeFileConfigApp()

        app.run("seampactGenerate", "seampactCheck", *cached)

        assertEquals(listOf("check", "generate"), app.stub.launchedRuns().map { it.substringBefore(' ') })
    }

    @Test
    fun aRefusedCheckFailsTheBuild() {
        val app = SampleApp(directory)
        app.writeFileConfigApp()
        ReferenceApp.failMarkerOf(app.stub.marker).writeText("")

        val drifted = app.fail("seampactCheck", *cached)

        assertTrue(ReferenceApp.STUB_REFUSAL_LINE in drifted.output, drifted.output)
        assertTrue("seampact check exited with status 1." in drifted.output, drifted.output)
        assertFalse("Configuration cache problems" in drifted.output, "a task run alone stores its configuration cache")
    }
}
