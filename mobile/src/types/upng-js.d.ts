declare module "upng-js" {
  export interface DecodedPng {
    width: number;
    height: number;
    depth: number;
    ctype: number;
    frames: unknown[];
    data: Uint8Array;
  }

  export function decode(buffer: ArrayBuffer): DecodedPng;
  export function toRGBA8(img: DecodedPng): ArrayBuffer[];
  const UPNG: {
    decode: typeof decode;
    toRGBA8: typeof toRGBA8;
  };
  export default UPNG;
}
