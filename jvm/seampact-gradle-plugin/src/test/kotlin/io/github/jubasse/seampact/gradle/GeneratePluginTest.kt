package io.github.jubasse.seampact.gradle

import io.github.jubasse.seampact.runner.fixtures.ReferenceApp
import org.gradle.testkit.runner.TaskOutcome
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.io.TempDir
import java.nio.file.Path
import kotlin.io.path.exists
import kotlin.io.path.writeText
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

// The plugin around the binary's run: the spring-boot roots compile with the app, a second run is up to date, a
// cleaned build takes the files from the build cache, the configuration cache follows the layout, and a failed run or
// layout fails the seampact tasks only.
class GeneratePluginTest {
    @TempDir
    lateinit var directory: Path

    private val cached = arrayOf("--build-cache", "--configuration-cache")

    @Test
    fun generatesCompilesAndCaches() {
        val app = SampleApp(directory)
        app.stub.writeGenerated("${SampleApp.SERVER_ROOT}/seampact-tasks.properties", "springdoc.api-docs.enabled=false")
        app.writeFileConfigApp()

        val first = app.run("compileJava", "processResources", *cached)
        assertEquals(TaskOutcome.SUCCESS, first.task(":seampactGenerate")?.outcome)
        assertTrue(directory.resolve(COMPILED_CLASS).exists(), "the generated interface compiles")
        assertTrue(directory.resolve("build/resources/main/seampact-tasks.properties").exists(), "the properties file is a resource")
        assertFalse(directory.resolve("build/resources/main/com").exists(), "the generated sources are not resources")
        assertTrue("${ReferenceApp.STUB_DOCUMENTS_LINE} generate" in first.output, first.output)
        assertTrue(ReferenceApp.STUB_WARNING_LINE in first.output, first.output)

        val second = app.run("compileJava", *cached)
        assertEquals(TaskOutcome.UP_TO_DATE, second.task(":seampactGenerate")?.outcome)

        val third = app.run("compileJava", *cached)
        assertTrue(REUSED_CONFIGURATION_CACHE in third.output, "the configuration cache is reused")

        val cleaned = app.run("clean", "compileJava", *cached)
        assertEquals(TaskOutcome.FROM_CACHE, cleaned.task(":seampactGenerate")?.outcome)
    }

    @Test
    fun discardsTheConfigurationCacheWhenTheLayoutChanges() {
        val app = SampleApp(directory)
        app.writeFileConfigApp()
        app.run("compileJava", *cached)
        val unchanged = app.run("compileJava", *cached)
        assertTrue(REUSED_CONFIGURATION_CACHE in unchanged.output, unchanged.output)

        app.stub.writeLayout(outDirectory = MOVED_OUT_DIRECTORY)
        app.stub.writeGenerated("$MOVED_OUT_DIRECTORY/server/com/example/MovedEndpoints.java", "package com.example;\n\npublic interface MovedEndpoints {\n}")
        app.write("contract/api.yaml", "api: { name: moved }")
        val moved = app.run("compileJava", *cached)

        assertFalse(REUSED_CONFIGURATION_CACHE in moved.output, moved.output)
        assertTrue(directory.resolve("build/classes/java/main/com/example/MovedEndpoints.class").exists(), "the new root is a source")
    }

    @Test
    fun onlyTheSpringBootRootsAreJavaSources() {
        val app = SampleApp(directory)
        app.stub.writeLayout(entries = mapOf("server" to "spring-boot", "web" to "nestjs"))
        app.stub.writeGenerated("${SampleApp.OUT_DIRECTORY}/web/NotJava.java", "not a Java source")
        app.writeFileConfigApp()

        val compiled = app.run("compileJava")

        assertEquals(TaskOutcome.SUCCESS, compiled.task(":compileJava")?.outcome)
        assertTrue(directory.resolve("${SampleApp.OUT_DIRECTORY}/web/NotJava.java").exists(), "the other root is still written")
    }

    @Test
    fun aFailedRunSaysWhyEvenWhenQuiet() {
        val app = SampleApp(directory)
        app.writeFileConfigApp()
        ReferenceApp.failMarkerOf(app.stub.marker).writeText("")

        val refused = app.fail("seampactGenerate", "--quiet")

        assertTrue(ReferenceApp.STUB_REFUSAL_LINE in refused.output, refused.output)
        assertTrue("seampact generate exited with status 1." in refused.output, refused.output)
    }

    @Test
    fun aLayoutOfAnotherFormatFailsTheSeampactTasksOnly() {
        val app = SampleApp(directory)
        app.stub.writeLayout(format = "seampact-layout/2")
        app.writeFileConfigApp()

        app.run("help")
        val refused = app.fail("seampactGenerate")

        assertTrue("binary.layout-unreadable" in refused.output && "seampact-layout/2" in refused.output, refused.output)
        assertEquals(emptyList(), app.stub.launchedRuns())
    }

    private companion object {
        const val COMPILED_CLASS = "build/classes/java/main/com/example/GeneratedEndpoints.class"
        const val MOVED_OUT_DIRECTORY = "build/generated/moved"
        const val REUSED_CONFIGURATION_CACHE = "Reusing configuration cache."
    }
}
