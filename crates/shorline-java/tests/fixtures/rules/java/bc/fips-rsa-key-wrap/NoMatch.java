package org.harborline.approved;

import org.bouncycastle.crypto.fips.FipsRSA;

/** Takes a factory made elsewhere, and makes one of this project's own. */
final class VaultKeyUse {
    String name(FipsRSA.KeyWrapOperatorFactory factory) {
        return factory.toString();
    }

    Object own() {
        return new Approved.KeyWrapOperatorFactory();
    }

    static final class Approved {
        static final class KeyWrapOperatorFactory {}
    }
}
