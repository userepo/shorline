package org.harborline.manifest;

import java.security.MessageDigest;
import org.bouncycastle.jcajce.provider.digest.Blake2b;

/** Fingerprints of the manifest, by the provider's own class. */
final class ManifestPrints {
    MessageDigest digest() {
        return new Blake2b.Blake2b256();
    }

    MessageDigest writtenInFull() {
        return new org.bouncycastle.jcajce.provider.digest.Blake2b.Blake2b256();
    }
}
