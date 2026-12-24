package io.github.jubasse.seampact.maven

import io.github.jubasse.seampact.ir.write.MANIFEST_FILE_NAME
import io.github.jubasse.seampact.runner.fixtures.ReferenceApp
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.io.TempDir
import java.nio.file.Path
import kotlin.test.assertEquals
import kotlin.test.assertTrue

// The Maven plugin writes, from the keys of its `<configuration>`, the spring-boot golden tree with the generated
// header.
class GoldenTreeTest {
    @TempDir
    lateinit var mavenDirectory: Path

    @Test
    fun theMavenPluginWritesTheGoldenTree() {
        val mavenRoot = generateWithMaven()

        // The writer's manifest of each root is its own record, not generated code: the golden has none.
        val generatedFiles = ENTRY_IDS.flatMap { treeOf(mavenRoot.resolve(it)).entries }.filter { (path, _) -> path != MANIFEST_FILE_NAME }
        val withoutHeaders = generatedFiles.associate { (path, text) ->
            assertTrue(text.startsWith(HEADER_START), "$path starts with the generated header")
            path to text.substringAfter('\n')
        }
        assertEquals(goldenTree(), withoutHeaders, "the plugin writes the spring-boot golden tree")
    }

    private fun generateWithMaven(): Path {
        val app = MavenApp(mavenDirectory)
        app.writePom(CONSUMER_CONFIGURATION + app.stubBinaryElement())

        val run = app.run("generate-sources")
        assertTrue(run.succeeded, "the Maven build generates the app from its <configuration>")

        return mavenDirectory.resolve("target/generated-sources/seampact")
    }

    private fun goldenTree(): Map<String, String> =
        treeOf(ReferenceApp.repositoryRoot.resolve("jvm/seampact-spring-boot/src/test/golden"))

    private companion object {
        const val HEADER_START = "// "

        // The golden tree's apis, each in its own package: every operation of tasks, getTask of tasksService.
        val ENTRY_IDS = listOf("tasks", "tasksService")

        const val CONSUMER_CONFIGURATION = """
            <outDir>target/generated-sources/seampact</outDir>
            <openapi>none</openapi>
            <sources><contract><path>contract</path></contract></sources>
            <targets>
              <target>
                <id>tasks</id>
                <use>io.github.jubasse:seampact-spring-boot</use>
                <api>tasks</api>
                <options><package>com.example.tasks.api</package></options>
              </target>
              <target>
                <id>tasksService</id>
                <use>io.github.jubasse:seampact-spring-boot</use>
                <api>tasksService</api>
                <operations><include><operation>getTask</operation></include></operations>
                <options><package>com.example.tasksservice.api</package></options>
              </target>
            </targets>
            """
    }
}
