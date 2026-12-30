package org.harborline.pairing;

import org.bouncycastle.crypto.agreement.ecjpake.ECJPAKECurves;
import org.bouncycastle.crypto.agreement.ecjpake.ECJPAKEParticipant;

/** Pairs a buoy with the harbor by a short code. */
final class BuoyPairing {
    ECJPAKEParticipant usual(String id, char[] code) {
        return new ECJPAKEParticipant(id, code);
    }

    ECJPAKEParticipant chosen(String id, char[] code) {
        return new ECJPAKEParticipant(id, code, ECJPAKECurves.NIST_P256);
    }
}
