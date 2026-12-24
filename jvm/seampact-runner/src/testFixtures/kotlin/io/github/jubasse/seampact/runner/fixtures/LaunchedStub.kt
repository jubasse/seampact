package io.github.jubasse.seampact.runner.fixtures

import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.add
import kotlinx.serialization.json.addJsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray
import kotlinx.serialization.json.putJsonObject
import java.nio.file.Path
import kotlin.io.path.exists
import kotlin.io.path.readLines
import kotlin.io.path.writeText

/**
 * The stub of the compiler binary in one test app ([ReferenceApp.writeLaunchedStub]), with the layout it prints and
 * the tree it writes. The app starts with a `contract` source, one spring-boot entry `server` under [outDirectory]
 * and one generated interface in it.
 */
public class LaunchedStub(private val appDirectory: Path, private val outDirectory: String) {
    public val binary: Path = appDirectory.resolve("stub-seampact")
    public val marker: Path = appDirectory.resolve("stub-ran")

    init {
        ReferenceApp.writeFile(appDirectory, "contract/api.yaml", "api: { name: tasks }")
        ReferenceApp.writeLaunchedStub(binary, marker)
        writeLayout()
        writeGenerated("$outDirectory/server/com/example/GeneratedEndpoints.java", "package com.example;\n\npublic interface GeneratedEndpoints {\n}")
    }

    /**
     * Writes the layout the stub prints: each entry of [entries], id to target, under [outDirectory]. The sources are
     * [mavenSources], or the app's `contract` directory without any. Relative paths are of the app directory.
     */
    public fun writeLayout(
        entries: Map<String, String> = mapOf("server" to "spring-boot"),
        outDirectory: String = this.outDirectory,
        mavenSources: Map<String, String> = emptyMap(),
        documentFiles: List<String> = emptyList(),
        documentDirectories: List<String> = emptyList(),
        allowLocal: Boolean = true,
        format: String = LAYOUT_FORMAT,
    ) {
        val layout: JsonObject = buildJsonObject {
            put("format", format)
            put("outDir", absolute(outDirectory))
            put("allowLocal", allowLocal)
            putJsonArray("entries") {
                entries.forEach { (id, use) ->
                    addJsonObject {
                        put("id", id)
                        put("use", use)
                        put("root", absolute("$outDirectory/$id"))
                    }
                }
            }
            putJsonArray("sources") {
                if (mavenSources.isEmpty()) {
                    addJsonObject {
                        put("name", "contract")
                        put("path", absolute("contract"))
                    }
                }
                mavenSources.forEach { (name, coordinates) ->
                    addJsonObject {
                        put("name", name)
                        put("maven", coordinates)
                    }
                }
            }
            putJsonObject("documents") {
                putJsonArray("files") { documentFiles.forEach { add(absolute(it)) } }
                putJsonArray("directories") { documentDirectories.forEach { add(absolute(it)) } }
            }
        }

        ReferenceApp.layoutFileOf(marker).writeText(layout.toString())
    }

    /** Adds a file to the tree the stub copies into the app directory on `generate`. */
    public fun writeGenerated(relativePath: String, text: String) {
        ReferenceApp.writeFile(ReferenceApp.generatedTreeOf(marker), relativePath, text)
    }

    /** What the stub logged so far, its `layout` runs aside: one line per run, the command and its arguments. */
    public fun launchedRuns(): List<String> =
        if (marker.exists()) marker.readLines().filterNot { it.startsWith("$LAYOUT_COMMAND ") } else emptyList()

    private fun absolute(relativePath: String): String = appDirectory.resolve(relativePath).toAbsolutePath().toString()

    public companion object {
        private const val LAYOUT_FORMAT = "seampact-layout/1"
        private const val LAYOUT_COMMAND = "layout"

        /** The `seampact.config.yaml` that matches the stub's first layout. */
        public fun configFor(outDirectory: String): String =
            """
            outDir: $outDirectory
            openapi: none
            sources:
              contract: { path: contract }
            targets:
              - { id: server, use: spring-boot, api: tasks, options: { package: com.example.tasks.api } }
            """
    }
}
