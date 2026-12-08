import { ImageResponse } from "next/og";

export const size = { width: 180, height: 180 };
export const contentType = "image/png";

/** Apple touch icon matching BrandMark (three bars). */
export default function AppleIcon() {
  return new ImageResponse(
    (
      <div
        style={{
          width: "100%",
          height: "100%",
          display: "flex",
          alignItems: "flex-end",
          justifyContent: "center",
          gap: 14,
          background: "#171C19",
          paddingBottom: 36,
          paddingLeft: 36,
          paddingRight: 36,
        }}
      >
        <div style={{ width: 28, height: 56, borderRadius: 4, background: "rgba(214, 178, 94, 0.7)" }} />
        <div style={{ width: 28, height: 96, borderRadius: 4, background: "#D6B25E" }} />
        <div style={{ width: 28, height: 72, borderRadius: 4, background: "rgba(214, 178, 94, 0.85)" }} />
      </div>
    ),
    { ...size }
  );
}
