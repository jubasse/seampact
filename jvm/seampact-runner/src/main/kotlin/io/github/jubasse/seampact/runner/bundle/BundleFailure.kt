package io.github.jubasse.seampact.runner.bundle

/** Why a `maven` bundle is not handed to the binary, with the codes every bundle reader shares. */
internal enum class BundleFailureCode(val code: String) {
    ARCHIVE_TOO_LARGE("bundle.archive-too-large"),
    ARCHIVE_INVALID("bundle.archive-invalid"),
    ARCHIVE_ENTRY_PATH("bundle.archive-entry-path"),
    ARCHIVE_ENTRY_TYPE("bundle.archive-entry-type"),
    ARCHIVE_ENTRY_DUPLICATE("bundle.archive-entry-duplicate"),
    ARCHIVE_TOO_MANY_ENTRIES("bundle.archive-too-many-entries"),
    ARCHIVE_EXTRACTED_TOO_LARGE("bundle.archive-extracted-too-large"),
    SOURCE_LOCAL("bundle.source-local"),
    ARTEFACT_UNREADABLE("bundle.artefact-unreadable"),
}

/**
 * Why a bundle is refused. [file] is the bundle path, archive entry or manifest the failure is about; [expected]
 * and [actual] are the two values that differ (the manifest's or the pin, and what was found). Untrusted names are
 * quoted in [message] and kept exact in [file].
 */
internal data class BundleFailure(
    val code: BundleFailureCode,
    val message: String,
    val fix: String,
    val file: String? = null,
    val expected: String? = null,
    val actual: String? = null,
)
