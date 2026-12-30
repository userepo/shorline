package org.harborline.approved;

import org.bouncycastle.crypto.fips.FipsAES;

/** Takes a factory made elsewhere, and makes one of this project's own. */
final class DrawerKeyUse {
    String name(FipsAES.KeyWrapOperatorFactory factory) {
        return factory.toString();
    }

    Object own() {
        return new Approved.KeyWrapOperatorFactory();
    }

    static final class Approved {
        static final class KeyWrapOperatorFactory {}
    }
}
