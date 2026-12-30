package org.harborline.manifest;

/** This project's own Blake2b, which is not BouncyCastle's. */
final class ManifestMarks {
    Object mark() {
        return new Blake2b.Blake2b256();
    }

    static final class Blake2b {
        static final class Blake2b256 {}
    }
}
