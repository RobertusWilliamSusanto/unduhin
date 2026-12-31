import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";

type DocumentMode = "pdf" | "docx" | "xlsx";
type DocumentSubTool = "merge" | "convert";
type ConvertFormat = "pdf" | "docx";

interface DocBridgeStatus {
  libreoffice_available: boolean;
  ms_word_available: boolean;
  can_convert: boolean;
}

interface DocConvertResult {
  output_path: string;
  engine_used: string;
  size_bytes: number;
}

interface DocConvertProgress {
  stage: string;
  message: string;
}

interface SelectedConvertFile {
  path: string;
  name: string;
  sizeBytes: number;
  sourceFormat: ConvertFormat;
}

interface DocumentInspectItem {
  path: string;
  file_name: string;
  file_type: DocumentMode;
  size_bytes: number;
  page_count: number | null;
  sheet_names: string[] | null;
  is_encrypted: boolean;
}

interface DocumentRow extends DocumentInspectItem {
  page_range: string;
}

interface MergeSplitResult {
  output_path: string;
  output_format: DocumentMode;
  total_pages: number;
  size_bytes: number;
}

interface DocMergeProgress {
  stage: string;
  current: number;
  total: number;
  message: string;
}

interface DocumentToolsTabProps {
  formatBytes: (bytes: number) => string;
}

const MODE_META: Record<
  DocumentMode,
  {
    label: string;
    dialogTitle: string;
    filterName: string;
    emptyTitle: string;
    emptyHint: string;
    rangeLabel: string;
    rangePlaceholder: string;
    minFiles: number;
  }
> = {
  pdf: {
    label: "PDF",
    dialogTitle: "Pilih File PDF",
    filterName: "Dokumen PDF",
    emptyTitle: "Pilih satu atau beberapa file PDF",
    emptyHint: "Gabung banyak PDF atau potong halaman tertentu (maks 50 MB/file, 1000 halaman output).",
    rangeLabel: "Rentang halaman",
    rangePlaceholder: "Semua (mis. 1-5, 8)",
    minFiles: 1,
  },
  docx: {
    label: "Word (.docx)",
    dialogTitle: "Pilih File Word (.docx)",
    filterName: "Dokumen Word",
    emptyTitle: "Pilih minimal 2 file Word (.docx)",
    emptyHint: "Menggabungkan teks dan tabel berurutan dengan gaya dari dokumen pertama (maks 50 MB/file).",
    rangeLabel: "",
    rangePlaceholder: "",
    minFiles: 2,
  },
  xlsx: {
    label: "Excel (.xlsx)",
    dialogTitle: "Pilih File Excel (.xlsx)",
    filterName: "Workbook Excel",
    emptyTitle: "Pilih satu atau beberapa file Excel (.xlsx)",
    emptyHint: "Menggabungkan sheet ke 1 workbook dengan penamaan otomatis jika bentrok (maks 200 sheet).",
    rangeLabel: "Rentang sheet",
    rangePlaceholder: "Semua (mis. 1-2)",
    minFiles: 1,
  },
};

export function DocumentToolsTab({ formatBytes }: DocumentToolsTabProps) {
  const [subTool, setSubTool] = useState<DocumentSubTool>("merge");
  const [mode, setMode] = useState<DocumentMode>("pdf");
  const [rows, setRows] = useState<DocumentRow[]>([]);
  const [outputName, setOutputName] = useState("");
  const [inspecting, setInspecting] = useState(false);
  const [processing, setProcessing] = useState(false);
  const [progress, setProgress] = useState<DocMergeProgress | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<MergeSplitResult | null>(null);

  const [bridgeStatus, setBridgeStatus] = useState<DocBridgeStatus | null>(null);
  const [checkingBridge, setCheckingBridge] = useState(false);
  const [convertFile, setConvertFile] = useState<SelectedConvertFile | null>(null);
  const [convertingDoc, setConvertingDoc] = useState(false);
  const [convertProgress, setConvertProgress] = useState<DocConvertProgress | null>(null);
  const [convertError, setConvertError] = useState<string | null>(null);
  const [convertResult, setConvertResult] = useState<DocConvertResult | null>(null);

  async function refreshBridgeStatus() {
    setCheckingBridge(true);
    try {
      const status = await invoke<DocBridgeStatus>("check_doc_bridge_status");
      setBridgeStatus(status);
    } catch {
      setBridgeStatus({
        libreoffice_available: false,
        ms_word_available: false,
        can_convert: false,
      });
    } finally {
      setCheckingBridge(false);
    }
  }

  useEffect(() => {
    let active = true;
    let unlistenMerge: (() => void) | undefined;
    let unlistenConvert: (() => void) | undefined;

    async function setup() {
      unlistenMerge = await listen<DocMergeProgress>("doc-merge-progress", (event) => {
        if (active) setProgress(event.payload);
      });
      unlistenConvert = await listen<DocConvertProgress>("doc-convert-progress", (event) => {
        if (active) setConvertProgress(event.payload);
      });
      try {
        const status = await invoke<DocBridgeStatus>("check_doc_bridge_status");
        if (active) setBridgeStatus(status);
      } catch {
        if (active) {
          setBridgeStatus({
            libreoffice_available: false,
            ms_word_available: false,
            can_convert: false,
          });
        }
      }
    }

    void setup();
    return () => {
      active = false;
      unlistenMerge?.();
      unlistenConvert?.();
    };
  }, []);

  const meta = MODE_META[mode];
  const hasEncrypted = rows.some((r) => r.is_encrypted);
  const canProcess =
    !inspecting && !processing && !hasEncrypted && rows.length >= meta.minFiles;

  function handleModeChange(nextMode: DocumentMode) {
    if (nextMode === mode || processing || inspecting) return;
    setMode(nextMode);
    setRows([]);
    setOutputName("");
    setError(null);
    setResult(null);
    setProgress(null);
  }

  async function handlePickFiles(append: boolean) {
    if (processing || inspecting) return;
    setError(null);
    try {
      const chosen = await open({
        multiple: true,
        title: append ? `Tambah ${meta.filterName}` : meta.dialogTitle,
        filters: [{ name: meta.filterName, extensions: [mode] }],
      });
      if (!chosen) return;
      const paths = Array.isArray(chosen) ? chosen : [chosen];
      if (paths.length === 0) return;

      setInspecting(true);
      const inspected = await invoke<DocumentInspectItem[]>("inspect_document_files", {
        paths,
        expectedMode: mode,
      });

      setResult(null);
      setRows((prev) => {
        const base = append ? prev : [];
        const seen = new Set(base.map((item) => item.path));
        const next = [...base];
        for (const item of inspected) {
          if (!seen.has(item.path)) {
            next.push({ ...item, page_range: "" });
            seen.add(item.path);
          }
        }
        return next;
      });
    } catch (err) {
      setError(typeof err === "string" ? err : String(err));
    } finally {
      setInspecting(false);
    }
  }

  function updateRange(path: string, value: string) {
    setRows((prev) =>
      prev.map((row) => (row.path === path ? { ...row, page_range: value } : row))
    );
  }

  function moveRow(index: number, delta: -1 | 1) {
    if (processing) return;
    const target = index + delta;
    if (target < 0 || target >= rows.length) return;
    setRows((prev) => {
      const next = [...prev];
      const [moved] = next.splice(index, 1);
      next.splice(target, 0, moved);
      return next;
    });
  }

  function removeRow(path: string) {
    if (processing) return;
    setRows((prev) => prev.filter((row) => row.path !== path));
  }

  function handleClear() {
    if (processing || inspecting) return;
    setRows([]);
    setOutputName("");
    setError(null);
    setResult(null);
    setProgress(null);
  }

  async function handleMergeOrSplit() {
    if (!canProcess) return;
    setProcessing(true);
    setError(null);
    setResult(null);
    setProgress({
      stage: "processing",
      current: 0,
      total: rows.length,
      message: "Memvalidasi dokumen...",
    });

    try {
      const res = await invoke<MergeSplitResult>("merge_and_split_documents", {
        request: {
          mode,
          items: rows.map((row) => ({
            path: row.path,
            page_range:
              mode === "docx" ? null : row.page_range.trim() ? row.page_range.trim() : null,
          })),
          output_name: outputName.trim() ? outputName.trim() : null,
        },
      });
      setResult(res);
    } catch (err) {
      setError(typeof err === "string" ? err : String(err));
    } finally {
      setProcessing(false);
    }
  }

  async function handlePickConvertFile() {
    if (convertingDoc) return;
    setConvertError(null);
    setConvertResult(null);
    try {
      const chosen = await open({
        multiple: false,
        title: "Pilih File PDF atau Word (.docx)",
        filters: [{ name: "Dokumen PDF & Word", extensions: ["pdf", "docx"] }],
      });
      if (!chosen || Array.isArray(chosen)) return;
      const [item] = await invoke<DocumentInspectItem[]>("inspect_document_files", {
        paths: [chosen],
        expectedMode: null,
      });
      if (!item || (item.file_type !== "pdf" && item.file_type !== "docx")) {
        setConvertError("Pilih file berformat .pdf atau .docx.");
        return;
      }
      if (item.is_encrypted) {
        setConvertError("PDF dilindungi kata sandi dan tidak dapat dikonversi.");
        return;
      }
      setConvertFile({
        path: item.path,
        name: item.file_name,
        sizeBytes: item.size_bytes,
        sourceFormat: item.file_type,
      });
    } catch (err) {
      setConvertError(typeof err === "string" ? err : String(err));
    }
  }

  async function handleConvertDocument() {
    if (!convertFile || !bridgeStatus?.can_convert || convertingDoc) return;
    const targetFormat: ConvertFormat = convertFile.sourceFormat === "pdf" ? "docx" : "pdf";
    setConvertingDoc(true);
    setConvertError(null);
    setConvertResult(null);
    setConvertProgress({ stage: "converting", message: "Menyiapkan konversi..." });

    try {
      const res = await invoke<DocConvertResult>("convert_document", {
        request: {
          input_path: convertFile.path,
          target_format: targetFormat,
        },
      });
      setConvertResult(res);
    } catch (err) {
      setConvertError(typeof err === "string" ? err : String(err));
    } finally {
      setConvertingDoc(false);
    }
  }

  const pct =
    progress && progress.total > 0
      ? Math.min(100, Math.round((progress.current / progress.total) * 100))
      : null;

  const targetConvertFormat: ConvertFormat | null = convertFile
    ? convertFile.sourceFormat === "pdf"
      ? "docx"
      : "pdf"
    : null;

  let activeBridgeLabel = "Memeriksa engine lokal...";
  if (bridgeStatus) {
    if (bridgeStatus.ms_word_available && bridgeStatus.libreoffice_available) {
      activeBridgeLabel = "Engine aktif: Microsoft Word & LibreOffice";
    } else if (bridgeStatus.ms_word_available) {
      activeBridgeLabel = "Engine aktif: Microsoft Word";
    } else if (bridgeStatus.libreoffice_available) {
      activeBridgeLabel = "Engine aktif: LibreOffice";
    } else {
      activeBridgeLabel = "Engine sistem belum terdeteksi";
    }
  }

  let actionLabel = "Gabungkan";
  if (processing) {
    actionLabel = "Memproses...";
  } else if (mode === "pdf") {
    actionLabel = rows.length === 1 ? "Potong & Simpan PDF" : `Gabung ${rows.length} PDF`;
  } else if (mode === "docx") {
    actionLabel = `Gabung ${rows.length} Word`;
  } else {
    actionLabel = rows.length === 1 ? "Simpan Ulang Sheet" : `Gabung ${rows.length} Excel`;
  }

  return (
    <>
      <div className="page-header">
        <div>
          <h2 className="page-title">Dokumen Lokal</h2>
          <p className="page-desc">
            Gabung &amp; potong file sesama format atau konversi PDF ↔ DOCX memakai aplikasi
            bawaan Windows.
          </p>
        </div>
        <span className="offline-badge">100% Offline</span>
      </div>

      <section className="card main-card" style={{ marginTop: "14px" }}>
        <div className="doc-subtool-row">
          <div className="format-group" role="tablist" aria-label="Pilih alat dokumen">
            <button
              type="button"
              role="tab"
              aria-selected={subTool === "merge"}
              className={`format-btn ${subTool === "merge" ? "active" : ""}`}
              onClick={() => setSubTool("merge")}
              disabled={processing || convertingDoc}
            >
              Gabung &amp; Potong
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={subTool === "convert"}
              className={`format-btn ${subTool === "convert" ? "active" : ""}`}
              onClick={() => setSubTool("convert")}
              disabled={processing || convertingDoc}
            >
              Konversi PDF ↔ DOCX
            </button>
          </div>
        </div>

        <div hidden={subTool !== "merge"}>
        <div className="doc-mode-row">
          <div className="format-group" role="radiogroup" aria-label="Pilih format dokumen">
            {(["pdf", "docx", "xlsx"] as DocumentMode[]).map((item) => (
              <button
                key={item}
                type="button"
                role="radio"
                aria-checked={mode === item}
                className={`format-btn ${mode === item ? "active" : ""}`}
                onClick={() => handleModeChange(item)}
                disabled={processing || inspecting}
              >
                {MODE_META[item].label}
              </button>
            ))}
          </div>
          <span className="muted-mono">
            Hasil: .{mode}
          </span>
        </div>

        <div className="dropzone-card">
          <div className="dropzone-copy">
            <span className="dropzone-title">
              {rows.length > 0 ? `${rows.length} file ${meta.label} dipilih` : meta.emptyTitle}
            </span>
            <span className="dropzone-hint">
              {inspecting ? "Memeriksa struktur file..." : meta.emptyHint}
            </span>
          </div>

          <div className="action-buttons">
            {rows.length > 0 && (
              <button
                type="button"
                className="btn-secondary"
                onClick={() => void handlePickFiles(true)}
                disabled={processing || inspecting}
              >
                Tambah File
              </button>
            )}
            {rows.length > 0 && (
              <button
                type="button"
                className="btn-ghost"
                onClick={handleClear}
                disabled={processing || inspecting}
              >
                Bersihkan
              </button>
            )}
            <button
              type="button"
              className="btn-secondary"
              onClick={() => void handlePickFiles(false)}
              disabled={processing || inspecting}
            >
              {inspecting ? "Memuat..." : `Pilih ${meta.label}`}
            </button>
          </div>
        </div>

        {mode === "docx" && (
          <p className="doc-note">
            Penggabungan Word memfokuskan isi teks dan tabel dari setiap file; gambar atau objek
            relasi dari file kedua dan seterusnya dilewati agar file hasil tetap valid.
          </p>
        )}

        {rows.length > 0 && (
          <>
            <ul className="doc-file-list" aria-label="Daftar file dokumen terpilih">
              {rows.map((row, idx) => {
                const countLabel =
                  row.file_type === "pdf"
                    ? row.is_encrypted
                      ? "Terenkripsi"
                      : `${row.page_count ?? 0} hal.`
                    : row.file_type === "xlsx"
                      ? `${row.page_count ?? 0} sheet`
                      : "Word";
                return (
                  <li key={row.path} className="doc-file-item">
                    <div className="doc-file-top">
                      <div className="selected-file-meta">
                        <span className="muted-mono">{idx + 1}.</span>
                        <span className="file-pill-name" title={row.file_name}>
                          {row.file_name}
                        </span>
                        <span
                          className={`doc-count-badge ${row.is_encrypted ? "doc-count-warn" : ""}`}
                        >
                          {countLabel}
                        </span>
                        <span className="muted-mono">{formatBytes(row.size_bytes)}</span>
                      </div>

                      <div className="order-actions">
                        <button
                          type="button"
                          className="btn-ghost btn-sm"
                          onClick={() => moveRow(idx, -1)}
                          disabled={processing || idx === 0}
                          aria-label={`Naikkan ${row.file_name}`}
                        >
                          Naik
                        </button>
                        <button
                          type="button"
                          className="btn-ghost btn-sm"
                          onClick={() => moveRow(idx, 1)}
                          disabled={processing || idx === rows.length - 1}
                          aria-label={`Turunkan ${row.file_name}`}
                        >
                          Turun
                        </button>
                        <button
                          type="button"
                          className="btn-ghost btn-sm"
                          onClick={() => removeRow(row.path)}
                          disabled={processing}
                          aria-label={`Hapus ${row.file_name}`}
                        >
                          Hapus
                        </button>
                      </div>
                    </div>

                    {mode !== "docx" && !row.is_encrypted && (
                      <div className="doc-range-row">
                        <label htmlFor={`range-${idx}`} className="doc-range-label">
                          {meta.rangeLabel}
                        </label>
                        <input
                          id={`range-${idx}`}
                          type="text"
                          className="doc-range-input"
                          placeholder={meta.rangePlaceholder}
                          value={row.page_range}
                          onChange={(e) => updateRange(row.path, e.target.value)}
                          disabled={processing}
                          autoComplete="off"
                          spellCheck={false}
                        />
                        {mode === "xlsx" && row.sheet_names && row.sheet_names.length > 0 && (
                          <span
                            className="field-hint doc-sheet-preview"
                            title={row.sheet_names.join(", ")}
                          >
                            {row.sheet_names
                              .map((s, i) => `${i + 1}: ${s}`)
                              .slice(0, 4)
                              .join(", ")}
                            {row.sheet_names.length > 4 ? "..." : ""}
                          </span>
                        )}
                      </div>
                    )}
                  </li>
                );
              })}
            </ul>

            {hasEncrypted && (
              <div className="alert-warn">
                Hapus file PDF yang dilindungi kata sandi sebelum melanjutkan.
              </div>
            )}

            <div className="doc-output-row">
              <div className="doc-output-field">
                <label htmlFor="doc-output-name" className="field-label">
                  Nama file hasil (opsional)
                </label>
                <div className="doc-output-input-wrap">
                  <input
                    id="doc-output-name"
                    type="text"
                    className="url-input"
                    placeholder="Otomatis dari nama file pertama"
                    value={outputName}
                    onChange={(e) => setOutputName(e.target.value)}
                    disabled={processing}
                    autoComplete="off"
                    spellCheck={false}
                  />
                  <span className="doc-ext-suffix">.{mode}</span>
                </div>
              </div>

              <button
                type="button"
                className="btn-primary"
                onClick={() => void handleMergeOrSplit()}
                disabled={!canProcess}
              >
                {actionLabel}
              </button>
            </div>
          </>
        )}

        {processing && progress && (
          <div className="progress-box" aria-live="polite">
            <div className="progress-track">
              <div
                className={`progress-fill ${pct === null ? "progress-indeterminate" : ""}`}
                style={pct !== null ? { width: `${pct}%` } : undefined}
              />
            </div>
            <div className="progress-meta">
              <span>{progress.message}</span>
              <span className="muted-mono">
                {progress.total > 0 ? `${progress.current}/${progress.total}` : ""}
              </span>
            </div>
          </div>
        )}

        {result && (
          <div className="alert-success">
            <strong>
              Berhasil disimpan ke Downloads ({result.total_pages}{" "}
              {result.output_format === "pdf"
                ? "halaman"
                : result.output_format === "xlsx"
                  ? "sheet"
                  : "dokumen"}
              , {formatBytes(result.size_bytes)}):
            </strong>
            <code className="saved-path">{result.output_path}</code>
          </div>
        )}

        {error && (
          <div className="alert-error">
            <p>{error}</p>
          </div>
        )}
        </div>

        <div hidden={subTool !== "convert"}>
          <div className="doc-bridge-row">
            <span className="engine-pill-left">
              <span
                className={`status-dot ${bridgeStatus?.can_convert ? "dot-ready" : "dot-pending"}`}
                aria-hidden="true"
              />
              <span className="doc-bridge-label">{activeBridgeLabel}</span>
            </span>
            <button
              type="button"
              className="btn-ghost btn-sm"
              onClick={() => void refreshBridgeStatus()}
              disabled={checkingBridge || convertingDoc}
            >
              {checkingBridge ? "Mengecek..." : "Cek Ulang"}
            </button>
          </div>

          {bridgeStatus && !bridgeStatus.can_convert && (
            <div className="alert-warn" style={{ marginTop: 0, marginBottom: "14px" }}>
              Konversi PDF ↔ DOCX membutuhkan Microsoft Word atau LibreOffice terpasang di Windows
              agar hasil tetap rapi tanpa membebani ukuran aplikasi.
            </div>
          )}

          <div className="dropzone-card">
            <div className="dropzone-copy">
              <span className="dropzone-title">
                {convertFile ? convertFile.name : "Pilih satu file PDF atau Word (.docx)"}
              </span>
              <span className="dropzone-hint">
                {convertFile
                  ? `${convertFile.sourceFormat.toUpperCase()} • ${formatBytes(convertFile.sizeBytes)} • maks 50 MB`
                  : "DOCX → PDF mengutamakan LibreOffice; PDF → DOCX mengutamakan Microsoft Word."}
              </span>
            </div>

            <div className="action-buttons">
              {convertFile && (
                <button
                  type="button"
                  className="btn-ghost"
                  onClick={() => {
                    setConvertFile(null);
                    setConvertError(null);
                    setConvertResult(null);
                    setConvertProgress(null);
                  }}
                  disabled={convertingDoc}
                >
                  Bersihkan
                </button>
              )}
              <button
                type="button"
                className="btn-secondary"
                onClick={() => void handlePickConvertFile()}
                disabled={convertingDoc}
              >
                Pilih File
              </button>
            </div>
          </div>

          {convertFile && targetConvertFormat && (
            <>
              <div className="convert-flow-bar">
                <div className="flow-side">
                  <span className="flow-badge flow-badge-origin">
                    {convertFile.sourceFormat.toUpperCase()}
                  </span>
                  <span className="file-pill-name" title={convertFile.name}>
                    {convertFile.name}
                  </span>
                </div>
                <span className="flow-arrow" aria-hidden="true">
                  &rarr;
                </span>
                <span className="flow-badge flow-badge-target">
                  {targetConvertFormat.toUpperCase()}
                </span>
              </div>

              <div className="controls-row">
                <span className="field-hint">
                  Hasil disimpan ke folder Downloads tanpa menimpa file yang sudah ada.
                </span>
                <button
                  type="button"
                  className="btn-primary"
                  onClick={() => void handleConvertDocument()}
                  disabled={!bridgeStatus?.can_convert || convertingDoc}
                >
                  {convertingDoc
                    ? "Mengonversi..."
                    : `Konversi ke ${targetConvertFormat.toUpperCase()}`}
                </button>
              </div>
            </>
          )}

          {convertingDoc && convertProgress && (
            <div className="progress-box" aria-live="polite">
              <div className="progress-track">
                <div className="progress-fill progress-indeterminate" />
              </div>
              <div className="progress-meta">
                <span>{convertProgress.message}</span>
              </div>
            </div>
          )}

          {convertResult && (
            <div className="alert-success">
              <strong>
                Berhasil dikonversi dengan {convertResult.engine_used} (
                {formatBytes(convertResult.size_bytes)}):
              </strong>
              <code className="saved-path">{convertResult.output_path}</code>
            </div>
          )}

          {convertError && (
            <div className="alert-error">
              <p>{convertError}</p>
            </div>
          )}
        </div>
      </section>
    </>
  );
}
