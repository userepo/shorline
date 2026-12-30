package org.harborline.approved;

import org.bouncycastle.crypto.fips.FipsEC;

/** Takes a factory made elsewhere, and makes one of this project's own. */
final class ChannelKeyUse {
    String name(FipsEC.DHAgreementFactory factory) {
        return factory.toString();
    }

    Object own() {
        return new Approved.DHAgreementFactory();
    }

    static final class Approved {
        static final class DHAgreementFactory {}
    }
}
