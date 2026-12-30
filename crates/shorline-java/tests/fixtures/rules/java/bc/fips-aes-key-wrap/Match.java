package org.harborline.approved;

import org.bouncycastle.crypto.fips.FipsAES;

/** Wraps the keys of one drawer. */
final class DrawerKeys {
    FipsAES.KeyWrapOperatorFactory factory() {
        return new FipsAES.KeyWrapOperatorFactory();
    }
}
