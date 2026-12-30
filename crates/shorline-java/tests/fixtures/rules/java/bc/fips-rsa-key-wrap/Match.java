package org.harborline.approved;

import org.bouncycastle.crypto.fips.FipsRSA;

/** Wraps the vault's keys for another harbor. */
final class VaultKeys {
    FipsRSA.KeyWrapOperatorFactory factory() {
        return new FipsRSA.KeyWrapOperatorFactory();
    }
}
