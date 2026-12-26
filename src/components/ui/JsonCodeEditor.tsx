import {
  type ReactNode,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";

interface JsonCodeEditorProps {
  value: string;
  onChange: (value: string) => void;
  placeholder?: string;
  ariaLabel?: string;
}

const LINE_HEIGHT_PX = 18;
const OVERSCAN_LINES = 8;
const DEFAULT_VIEWPORT_HEIGHT = 240;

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
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const savedScrollRef = useRef({ top: 0, left: 0 });

  const [editing, setEditing] = useState(false);
  const [windowStart, setWindowStart] = useState(0);
  const [viewportHeight, setViewportHeight] = useState(DEFAULT_VIEWPORT_HEIGHT);

  const { lines, maxLineLen } = useMemo(() => {
    if (value.length === 0) {
      return { lines: [] as string[], maxLineLen: 0 };
    }
    const split = value.split("\n");
    let longest = 0;
    for (let i = 0; i < split.length; i += 1) {
      if (split[i].length > longest) longest = split[i].length;
    }
    return { lines: split, maxLineLen: longest };
  }, [value]);

  const totalLines = lines.length;
  const visibleCount = Math.max(
    12,
    Math.ceil(viewportHeight / LINE_HEIGHT_PX) + OVERSCAN_LINES * 2
  );
  const startLine = Math.max(0, Math.min(windowStart, Math.max(0, totalLines - visibleCount)));
  const endLine = Math.min(totalLines, startLine + visibleCount);
  const visibleText = useMemo(
    () => (totalLines > 0 ? lines.slice(startLine, endLine).join("\n") : ""),
    [endLine, lines, startLine, totalLines]
  );
  const highlighted = useMemo(() => tokenizeJson(visibleText), [visibleText]);

  useEffect(() => {
    if (startLine !== windowStart) {
      setWindowStart(startLine);
      if (startLine === 0) {
        savedScrollRef.current = { ...savedScrollRef.current, top: 0 };
        if (preRef.current) preRef.current.scrollTop = 0;
      }
    }
  }, [startLine, windowStart]);

  useEffect(() => {
    const el = preRef.current;
    if (!el) return;
    const measure = () => {
      if (el.clientHeight > 0) {
        setViewportHeight((prev) => (prev === el.clientHeight ? prev : el.clientHeight));
      }
    };
    measure();
    if (typeof ResizeObserver === "function") {
      const ro = new ResizeObserver(measure);
      ro.observe(el);
      return () => ro.disconnect();
    }
    return undefined;
  }, []);

  useLayoutEffect(() => {
    const { top, left } = savedScrollRef.current;
    if (editing) {
      const ta = textareaRef.current;
      if (ta) {
        ta.scrollTop = top;
        ta.scrollLeft = left;
        ta.focus({ preventScroll: true });
      }
      if (preRef.current) {
        preRef.current.scrollTop = top;
        preRef.current.scrollLeft = left;
      }
    } else if (preRef.current) {
      preRef.current.scrollTop = top;
      preRef.current.scrollLeft = left;
    }
  }, [editing]);

  function updateWindowForScroll(scrollTop: number) {
    const nextStart = Math.max(0, Math.floor(scrollTop / LINE_HEIGHT_PX) - OVERSCAN_LINES);
    setWindowStart((prev) => (prev === nextStart ? prev : nextStart));
  }

  function handlePreScroll(e: React.UIEvent<HTMLPreElement>) {
    if (editing) return;
    const el = e.currentTarget;
    savedScrollRef.current = { top: el.scrollTop, left: el.scrollLeft };
    updateWindowForScroll(el.scrollTop);
  }

  function handleTextareaScroll(e: React.UIEvent<HTMLTextAreaElement>) {
    const ta = e.currentTarget;
    savedScrollRef.current = { top: ta.scrollTop, left: ta.scrollLeft };
    if (preRef.current) {
      preRef.current.scrollTop = ta.scrollTop;
      preRef.current.scrollLeft = ta.scrollLeft;
    }
    updateWindowForScroll(ta.scrollTop);
  }

  function handlePreClick(e: React.MouseEvent<HTMLPreElement>) {
    if (editing) return;
    const el = e.currentTarget;
    if (el.clientWidth > 0 && el.clientHeight > 0) {
      const rect = el.getBoundingClientRect();
      if (
        e.clientX - rect.left >= el.clientWidth ||
        e.clientY - rect.top >= el.clientHeight
      ) {
        return;
      }
    }
    const sel = window.getSelection();
    if (
      sel &&
      !sel.isCollapsed &&
      sel.toString().length > 0 &&
      el.contains(sel.anchorNode) &&
      el.contains(sel.focusNode)
    ) {
      return;
    }
    savedScrollRef.current = { top: el.scrollTop, left: el.scrollLeft };
    setEditing(true);
  }

  function handlePreKeyDown(e: React.KeyboardEvent<HTMLPreElement>) {
    if (editing || e.ctrlKey || e.altKey || e.metaKey) return;
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      savedScrollRef.current = {
        top: e.currentTarget.scrollTop,
        left: e.currentTarget.scrollLeft,
      };
      setEditing(true);
    }
  }

  function handleTextareaBlur(e: React.FocusEvent<HTMLTextAreaElement>) {
    savedScrollRef.current = {
      top: e.currentTarget.scrollTop,
      left: e.currentTarget.scrollLeft,
    };
    setEditing(false);
  }

  return (
    <div className="json-editor">
      <pre
        ref={preRef}
        className="json-editor-highlight"
        data-editing={editing ? "true" : "false"}
        aria-hidden={editing ? true : undefined}
        role={editing ? undefined : "textbox"}
        aria-multiline={editing ? undefined : true}
        aria-label={editing ? undefined : ariaLabel}
        tabIndex={editing ? undefined : 0}
        onScroll={handlePreScroll}
        onClick={handlePreClick}
        onKeyDown={handlePreKeyDown}
      >
        {totalLines > 0 ? (
          <span
            className="json-editor-spacer"
            style={{
              height: `${totalLines * LINE_HEIGHT_PX}px`,
              minWidth: `${maxLineLen}ch`,
            }}
          >
            <span
              className="json-editor-window"
              style={{ transform: `translateY(${startLine * LINE_HEIGHT_PX}px)` }}
            >
              {highlighted}
            </span>
          </span>
        ) : (
          <span className="json-editor-placeholder">{placeholder}</span>
        )}
      </pre>
      {editing && (
        <textarea
          ref={textareaRef}
          className="json-editor-input"
          wrap="off"
          aria-label={ariaLabel}
          placeholder={placeholder}
          spellCheck={false}
          autoCapitalize="off"
          autoComplete="off"
          autoCorrect="off"
          value={value}
          onChange={(e) => onChange(e.target.value)}
          onScroll={handleTextareaScroll}
          onBlur={handleTextareaBlur}
        />
      )}
    </div>
  );
}
