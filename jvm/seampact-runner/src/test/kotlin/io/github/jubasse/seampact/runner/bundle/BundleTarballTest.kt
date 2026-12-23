package io.github.jubasse.seampact.runner.bundle

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.boolean
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import java.nio.file.Path
import java.util.Base64
import kotlin.io.path.readText
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

// The archive vectors every bundle reader proves itself on (`packages/core/spec/vectors/bundle`).
class BundleTarballTest {
    @Test
    fun givesEachArchiveVectorsOutcome() {
        val vectors = Path.of(System.getProperty("seampact.repositoryRoot"), "packages/core/spec/vectors/bundle/vectors.json")
        val archives = Json.parseToJsonElement(vectors.readText()).jsonObject.getValue("archives").jsonArray.map { it.jsonObject }
        assertTrue(archives.isNotEmpty())

        for (archive in archives) {
            val expected = archive.getValue("expected").jsonObject
            val failures = expected["failures"]?.jsonArray.orEmpty().map { it.jsonObject }
                .map { it.getValue("code").jsonPrimitive.content to it["file"]?.jsonPrimitive?.contentOrNull }
            val id = archive.getValue("id").jsonPrimitive.content

            when (val read = BundleTarball.read(Base64.getDecoder().decode(archive.getValue("base64").jsonPrimitive.content))) {
                is BundleArchiveRead.Read -> {
                    assertTrue(expected.getValue("ok").jsonPrimitive.boolean, id)
                    assertEquals(expected.getValue("paths").jsonArray.map { it.jsonPrimitive.content }, read.entries.map { it.path }, id)
                }
                is BundleArchiveRead.Refused -> assertEquals(failures, read.failures.map { it.code.code to it.file }, id)
            }
        }
    }
}
