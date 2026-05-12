"use client";

import React, { useState, useEffect } from "react";
import { Maximize2, Save, Eye, Code, Type, Image as ImageIcon, Video } from "lucide-react";
import { clsx } from "clsx";

interface CozmioEditorProps {
  initialValue?: string;
  onSave?: (content: string) => void;
  title?: string;
}

export default function CozmioEditor({ initialValue = "", onSave, title = "Untitled Article" }: CozmioEditorProps) {
  const [content, setContent] = useState(initialValue);
  const [mode, setMode] = useState<"edit" | "preview" | "split">("split");
  const [isSaving, setIsSaving] = useState(false);

  useEffect(() => {
    setContent(initialValue);
  }, [initialValue]);

  const handleSave = async () => {
    setIsSaving(true);
    if (onSave) await onSave(content);
    setIsSaving(false);
  };

  return (
    <div className="flex flex-col h-full bg-white border rounded-xl overflow-hidden shadow-sm">
      {/* Toolbar */}
      <div className="flex items-center justify-between px-4 py-2 border-b bg-gray-50/50">
        <div className="flex items-center gap-2">
          <span className="text-sm font-medium text-gray-500 mr-4">{title}</span>
          <button 
            onClick={() => setMode("edit")}
            className={clsx("p-1.5 rounded-md transition-colors", mode === "edit" ? "bg-white shadow-sm text-blue-600" : "text-gray-500 hover:bg-gray-100")}
          >
            <Type size={18} />
          </button>
          <button 
            onClick={() => setMode("split")}
            className={clsx("p-1.5 rounded-md transition-colors", mode === "split" ? "bg-white shadow-sm text-blue-600" : "text-gray-500 hover:bg-gray-100")}
          >
            <Code size={18} />
          </button>
          <button 
            onClick={() => setMode("preview")}
            className={clsx("p-1.5 rounded-md transition-colors", mode === "preview" ? "bg-white shadow-sm text-blue-600" : "text-gray-500 hover:bg-gray-100")}
          >
            <Eye size={18} />
          </button>
          <div className="w-px h-4 bg-gray-300 mx-2" />
          <button className="p-1.5 text-gray-500 hover:bg-gray-100 rounded-md transition-colors">
            <ImageIcon size={18} />
          </button>
          <button className="p-1.5 text-gray-500 hover:bg-gray-100 rounded-md transition-colors">
            <Video size={18} />
          </button>
        </div>

        <div className="flex items-center gap-2">
          <button 
            onClick={handleSave}
            disabled={isSaving}
            className="flex items-center gap-2 px-4 py-1.5 bg-blue-600 text-white rounded-lg text-sm font-medium hover:bg-blue-700 transition-colors disabled:opacity-50"
          >
            <Save size={16} />
            {isSaving ? "Saving..." : "Save"}
          </button>
        </div>
      </div>

      {/* Editor Body */}
      <div className="flex flex-1 overflow-hidden">
        {(mode === "edit" || mode === "split") && (
          <textarea
            value={content}
            onChange={(e) => setContent(e.target.value)}
            placeholder="Start writing your masterpiece..."
            className={clsx(
              "flex-1 p-8 outline-none resize-none font-mono text-[15px] leading-relaxed bg-gray-50/20",
              mode === "split" ? "border-r" : ""
            )}
          />
        )}
        
        {(mode === "preview" || mode === "split") && (
          <div className="flex-1 overflow-y-auto p-8 bg-white">
            <div className="prose prose-slate prose-lg max-w-none prose-headings:font-semibold prose-a:text-blue-600">
              {/* This is where a real Markdown parser would go. For now, we simulate the feel */}
              {content.split("\n").map((line, i) => (
                <React.Fragment key={i}>
                  {line.startsWith("# ") ? (
                    <h1 className="text-3xl font-bold mb-4">{line.replace("# ", "")}</h1>
                  ) : line.startsWith("## ") ? (
                    <h2 className="text-2xl font-bold mt-6 mb-3">{line.replace("## ", "")}</h2>
                  ) : line.trim() === "" ? (
                    <div className="h-4" />
                  ) : (
                    <p className="text-gray-700 mb-2 leading-relaxed">{line}</p>
                  )}
                </React.Fragment>
              ))}
              {content === "" && (
                <div className="flex flex-col items-center justify-center h-full text-gray-400 italic">
                  Preview will appear here...
                </div>
              )}
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
