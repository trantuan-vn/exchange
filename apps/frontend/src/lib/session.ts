import { hashMessage } from "viem";
import { getExchangeClient } from "./api";

type RawSigner = {
  signRawPayload: (input: {
    signWith: string;
    payload: string;
    encoding: "PAYLOAD_ENCODING_HEXADECIMAL";
    hashFunction: "HASH_FUNCTION_NO_OP";
  }) => Promise<{ r: string; s: string; v: string }>;
};

export function sessionMessage(address: string, nonce: string, issuedAt: number): string {
  return `exchange.session.v1\n${address.toLowerCase()}\n${nonce}\n${issuedAt}`;
}

function hex(value: string): string {
  return value.replace(/^0x/i, "");
}

export async function openWalletSession(signer: RawSigner, address: string) {
  const nonce = crypto.randomUUID();
  const issuedAt = Date.now();
  const digest = hashMessage(sessionMessage(address, nonce, issuedAt));
  const signed = await signer.signRawPayload({
    signWith: address,
    payload: digest.slice(2),
    encoding: "PAYLOAD_ENCODING_HEXADECIMAL",
    hashFunction: "HASH_FUNCTION_NO_OP",
  });
  const signature = `0x${hex(signed.r)}${hex(signed.s)}${hex(signed.v).padStart(2, "0")}`;
  const client = getExchangeClient();
  const session = await client.rest.openSession({
    signing_address: address.toLowerCase(),
    nonce,
    issued_at: issuedAt,
    signature,
  });
  client.setSessionToken(session.token);
  return session;
}
