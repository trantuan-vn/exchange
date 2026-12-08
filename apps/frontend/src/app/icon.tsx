import { ImageResponse } from "next/og";

export const size = { width: 32, height: 32 };
export const contentType = "image/png";

/** Browser tab icon matching BrandMark (three bars). */
export default function Icon() {
  return new ImageResponse(
    (
      <div
        style={{
          width: "100%",
          height: "100%",
          display: "flex",
          alignItems: "flex-end",
          justifyContent: "center",
          gap: 3,
          background: "rgba(184, 146, 47, 0.18)",
          borderRadius: 8,
          paddingBottom: 6,
          paddingLeft: 6,
          paddingRight: 6,
        }}
      >
        <div style={{ width: 5, height: 10, borderRadius: 1, background: "rgba(184, 146, 47, 0.75)" }} />
        <div style={{ width: 5, height: 18, borderRadius: 1, background: "#B8922F" }} />
        <div style={{ width: 5, height: 13, borderRadius: 1, background: "rgba(184, 146, 47, 0.85)" }} />
      </div>
    ),
    { ...size }
  );
}
