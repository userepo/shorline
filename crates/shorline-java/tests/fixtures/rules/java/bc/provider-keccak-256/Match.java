package org.harborline.ledger;

import java.security.MessageDigest;
import org.bouncycastle.jcajce.provider.digest.Keccak;

/** Fingerprints of the ledger, by the provider's own class. */
final class LedgerPrints {
    MessageDigest digest() {
        return new Keccak.Digest256();
    }

    MessageDigest writtenInFull() {
        return new org.bouncycastle.jcajce.provider.digest.Keccak.Digest256();
    }
}
