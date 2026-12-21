import { type ReactNode, useMemo, useRef } from "react";

interface JsonCodeEditorProps {
  value: string;
  onChange: (value: string) => void;
  placeholder?: string;
  ariaLabel?: string;
}

const JSON_TOKEN_REGEX =
  /("(?:\\u[\da-fA-F]{4}|\\[^u]|[^\\"])*"(\s*:)?|\b(?:true|false|null)\b|-?\d+(?:\.\d*)?(?:[eE][+-]?\d+)?|[{}[\],:])/g;

function tokenizeJson(src: string): ReactNode[] {
  if (!src) return [];
  const nodes: ReactNode[] = [];
  let lastIndex = 0;
  let match: RegExpExecArray | null;
  let key = 0;
  JSON_TOKEN_REGEX.lastIndex = 0;

  while ((match = JSON_TOKEN_REGEX.exec(src)) !== null) {
    if (match.index > lastIndex) {
      nodes.push(src.slice(lastIndex, match.index));
    }
    const token = match[0];
    let cls = "json-tok-punct";
    if (token.startsWith('"')) {
      if (match[2]) {
        const colonIdx = token.lastIndexOf(":");
        nodes.push(
          <span key={`k-${key++}`} className="json-tok-key">
            {token.slice(0, colonIdx)}
          </span>
        );
        nodes.push(
          <span key={`c-${key++}`} className="json-tok-punct">
            {token.slice(colonIdx)}
          </span>
        );
        lastIndex = JSON_TOKEN_REGEX.lastIndex;
        continue;
      }
      cls = "json-tok-string";
    } else if (token === "true" || token === "false" || token === "null") {
      cls = "json-tok-bool";
    } else if (/^-?\d/.test(token)) {
      cls = "json-tok-number";
    }
    nodes.push(
      <span key={`t-${key++}`} className={cls}>
        {token}
      </span>
    );
    lastIndex = JSON_TOKEN_REGEX.lastIndex;
  }

  if (lastIndex < src.length) {
    nodes.push(src.slice(lastIndex));
  }
  return nodes;
}

export function JsonCodeEditor({
  value,
  onChange,
  placeholder,
  ariaLabel = "JSON editor",
}: JsonCodeEditorProps) {
  const preRef = useRef<HTMLPreElement | null>(null);
  const highlighted = useMemo(() => tokenizeJson(value), [value]);

  function syncScroll(e: React.UIEvent<HTMLTextAreaElement>) {
    if (!preRef.current) return;
    preRef.current.scrollTop = e.currentTarget.scrollTop;
    preRef.current.scrollLeft = e.currentTarget.scrollLeft;
  }

  return (
    <div className="json-editor">
      <pre ref={preRef} className="json-editor-highlight" aria-hidden="true">
        {value.length > 0 ? (
          <>
            {highlighted}
            {value.endsWith("\n") ? " " : ""}
          </>
        ) : null}
      </pre>
      <textarea
        className="json-editor-input"
        aria-label={ariaLabel}
        placeholder={placeholder}
        spellCheck={false}
        autoCapitalize="off"
        autoComplete="off"
        autoCorrect="off"
        value={value}
        onChange={(e) => onChange(e.target.value)}
        onScroll={syncScroll}
      />
    </div>
  );
}
