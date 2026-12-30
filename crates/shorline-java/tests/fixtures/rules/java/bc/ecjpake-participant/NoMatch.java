package org.harborline.pairing;

import org.bouncycastle.crypto.agreement.ecjpake.ECJPAKEParticipant;
import org.bouncycastle.crypto.agreement.ecjpake.ECJPAKERound1Payload;

/** Uses a participant made elsewhere. */
final class BuoyPairingReply {
    ECJPAKERound1Payload first(ECJPAKEParticipant participant) {
        return participant.createRound1PayloadToSend();
    }
}
