package io.github.jubasse.seampact.runner

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

// The layout a build declares its inputs and outputs from is the one the binary prints, and only in the known format.
class AppLayoutTest {
    @Test
    fun readsWhatTheBinaryPrints() {
        val read = parsedLayout(
            """
            {"format":"seampact-layout/1","outDir":"/app/out","allowLocal":false,
             "entries":[{"id":"server","use":"spring-boot","root":"/app/out/server"},{"id":"web","use":"nestjs","root":"/app/out/web"}],
             "sources":[{"name":"contract","path":"/app/contract"},{"name":"shared","maven":"com.example:contract:1.0.0"},{"name":"released"}],
             "documents":{"files":["/app/openapi/t.yaml"],"directories":["/app/openapi"]}}
            """,
        )

        val spring = EntryLayout("server", "spring-boot", "/app/out/server")
        val web = EntryLayout("web", "nestjs", "/app/out/web")
        assertNull(read.problem)
        assertEquals(
            AppLayout(false, listOf(spring, web), listOf("/app/contract"), mapOf("shared" to "com.example:contract:1.0.0"), listOf("/app/openapi/t.yaml"), listOf("/app/openapi")),
            read.layout,
        )
        assertEquals(listOf(spring), read.layout.springEntries)
    }

    @Test
    fun refusesAnotherFormatAMissingMemberAndTextThatIsNoLayout() {
        assertUnreadable("""{"format":"seampact-layout/2"}""", "'seampact-layout/2'")
        assertUnreadable("""{"format":"seampact-layout/1","entries":[],"documents":{}}""", "it has no 'sources'")
        assertUnreadable("seampact 2.0.0", "it is not a JSON object")
        assertUnreadable("", "it is not a JSON object")
    }

    private fun assertUnreadable(text: String, reason: String) {
        val read = parsedLayout(text)

        assertEquals(AppLayout.EMPTY, read.layout)
        assertTrue(read.problem.orEmpty().startsWith("binary.layout-unreadable: ") && reason in read.problem.orEmpty(), "${read.problem}")
    }
}
