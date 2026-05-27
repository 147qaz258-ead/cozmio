import React from "react";
import { Img, staticFile } from "remotion";
import { hasImage } from "../imageManifest";

// 如果 public/images/<filename> 存在（在 build manifest 里），渲染真实图片；
// 否则渲染 fallback。
//
// 重新生成 manifest：
//   powershell -ExecutionPolicy Bypass -File scripts\build-image-manifest.ps1
export const SmartImage: React.FC<{
  filename: string;
  fallback: React.ReactNode;
  containerStyle?: React.CSSProperties;
  imgStyle?: React.CSSProperties;
  alt?: string;
}> = ({ filename, fallback, containerStyle, imgStyle, alt = "" }) => {
  if (hasImage(filename)) {
    return (
      <div style={{ overflow: "hidden", ...containerStyle }}>
        <Img
          src={staticFile(`images/${filename}`)}
          alt={alt}
          style={{
            width: "100%",
            height: "100%",
            objectFit: "cover",
            display: "block",
            ...imgStyle,
          }}
        />
      </div>
    );
  }
  return <div style={containerStyle}>{fallback}</div>;
};
