package io.github.jubasse.seampact.gradle

import org.gradle.testkit.runner.TaskOutcome
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.io.TempDir
import java.nio.file.Path
import kotlin.io.path.deleteExisting
import kotlin.io.path.exists
import kotlin.test.assertEquals
import kotlin.test.assertTrue

// The inputs and outputs of `seampactGenerate` the layout names: the listed documents are output files, unlisted
// default documents keep the task running, and a `path` source is an input.
class DocumentsTest {
    @TempDir
    lateinit var directory: Path

    @Test
    fun aDeletedListedDocumentIsWrittenAgain() {
        val app = SampleApp(directory)
        app.stub.writeLayout(documentFiles = listOf(DOCUMENT))
        app.stub.writeGenerated(DOCUMENT, "openapi: 3.1.0")
        app.writeFileConfigApp()
        app.run("seampactGenerate")
        assertEquals(TaskOutcome.UP_TO_DATE, app.run("seampactGenerate").task(":seampactGenerate")?.outcome)

        directory.resolve(DOCUMENT).deleteExisting()
        val again = app.run("seampactGenerate")

        assertEquals(TaskOutcome.SUCCESS, again.task(":seampactGenerate")?.outcome)
        assertTrue(directory.resolve(DOCUMENT).exists())
    }

    @Test
    fun runsAgainWhileTheDefaultDocumentsAreUnlisted() {
        val app = SampleApp(directory)
        app.stub.writeLayout(documentDirectories = listOf("openapi"))
        app.writeFileConfigApp()
        app.run("seampactGenerate")

        val again = app.run("seampactGenerate", "--build-cache")

        assertEquals(TaskOutcome.SUCCESS, again.task(":seampactGenerate")?.outcome)
    }

    @Test
    fun anEditedPathSourceRunsTheTaskAgain() {
        val app = SampleApp(directory)
        app.writeFileConfigApp()
        app.run("seampactGenerate")

        app.write("contract/notes.yaml", "edited: true")
        val edited = app.run("seampactGenerate")

        assertEquals(TaskOutcome.SUCCESS, edited.task(":seampactGenerate")?.outcome)
    }

    private companion object {
        const val DOCUMENT = "openapi/tasks.yaml"
    }
}
