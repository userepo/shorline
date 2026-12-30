package org.harborline.approved;

import org.bouncycastle.crypto.fips.FipsEC;

/** Agrees the key of a channel between harbors. */
final class ChannelKeys {
    FipsEC.DHAgreementFactory factory() {
        return new FipsEC.DHAgreementFactory();
    }
}
