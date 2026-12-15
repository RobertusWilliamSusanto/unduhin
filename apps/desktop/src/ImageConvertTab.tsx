import { useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import * as pdfjsLib from "pdfjs-dist";
import pdfWorkerUrl from "pdfjs-dist/build/pdf.worker.min.mjs?url";
import type { LocalFileInfo } from "./MediaConvertTab";

pdfjsLib.GlobalWorkerOptions.workerSrc = pdfWorkerUrl;

type ImageTargetFormat = "jpg" | "png" | "webp" | "bmp" | "ico" | "pdf";
type PdfExtractFormat = "png" | "jpg" | "webp";
type PdfQualityDpi = 150 | 200;

interface PdfDocInfo {
  path: string;
  name: string;
  sizeBytes: number;
  pageCount: number;
}

interface ImageConvertTabProps {
  formatBytes: (bytes: number) => string;
}

const IMAGE_TARGETS: { value: ImageTargetFormat; label: string }[] = [
  { value: "jpg", label: "JPG" },
  { value: "png", label: "PNG" },
  { value: "webp", label: "WEBP" },
  { value: "bmp", label: "BMP" },
  { value: "ico", label: "ICO" },
];

const PDF_IMAGE_TARGETS: { value: PdfExtractFormat; label: string }[] = [
  { value: "png", label: "PNG" },
  { value: "jpg", label: "JPG" },
  { value: "webp", label: "WEBP" },
];

const MAX_PDF_PAGES = 50;

function getNormalizedExt(name: string): string {
  const dot = name.lastIndexOf(".");
  if (dot < 0) return "";
  const raw = name.slice(dot + 1).toLowerCase();
  return raw === "jpeg" ? "jpg" : raw;
}

function pickDefaultImageTarget(files: LocalFileInfo[]): ImageTargetFormat {
  if (files.length === 1) {
    const src = getNormalizedExt(files[0].name);
    return src === "png" ? "jpg" : "png";
  }
  return "pdf";
}

function canvasToBytes(canvas: HTMLCanvasElement, format: PdfExtractFormat): Promise<Uint8Array> {
  const mime =
    format === "png" ? "image/png" : format === "webp" ? "image/webp" : "image/jpeg";
  const quality = format === "png" ? undefined : 0.92;
  return new Promise((resolve, reject) => {
    canvas.toBlob(
      (blob) => {
        if (!blob) {
          reject(new Error("Gagal merender halaman PDF ke gambar."));
          return;
        }
        blob
          .arrayBuffer()
          .then((buf) => resolve(new Uint8Array(buf)))
          .catch(reject);
      },
      mime,
      quality
    );
  });
}

export function ImageConvertTab({ formatBytes }: ImageConvertTabProps) {
  const [files, setFiles] = useState<LocalFileInfo[]>([]);
  const [imageFormat, setImageFormat] = useState<ImageTargetFormat>("pdf");

  const [pdfInfo, setPdfInfo] = useState<PdfDocInfo | null>(null);
  const [pdfExtractFormat, setPdfExtractFormat] = useState<PdfExtractFormat>("png");
  const [pdfDpi, setPdfDpi] = useState<PdfQualityDpi>(150);
  const [pdfProgress, setPdfProgress] = useState<{ current: number; total: number } | null>(null);

  const [loadingInput, setLoadingInput] = useState(false);
  const [converting, setConverting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [savedPaths, setSavedPaths] = useState<string[]>([]);
  const [exportFolder, setExportFolder] = useState<string | null>(null);

  const cancelPdfRef = useRef(false);

  async function inspectSelectedPdf(chosenPath: string) {
    setLoadingInput(true);
    setError(null);
    try {
      const [infos, rawBytes] = await Promise.all([
        invoke<LocalFileInfo[]>("inspect_local_files", { paths: [chosenPath] }),
        invoke<number[]>("read_pdf_bytes", { path: chosenPath }),
      ]);
      const meta = infos[0];
      if (!meta) {
        throw new Error("Gagal membaca informasi file PDF.");
      }

      const loadingTask = pdfjsLib.getDocument({ data: new Uint8Array(rawBytes) });
      const doc = await loadingTask.promise;
      try {
        if (doc.numPages > MAX_PDF_PAGES) {
          throw new Error(
            `PDF memiliki ${doc.numPages} halaman (batas maksimal ${MAX_PDF_PAGES} halaman).`
          );
        }
        setFiles([]);
        setSavedPaths([]);
        setExportFolder(null);
        setPdfInfo({
          path: meta.path,
          name: meta.name,
          sizeBytes: meta.size_bytes,
          pageCount: doc.numPages,
        });
      } finally {
        await doc.destroy();
      }
    } catch (err) {
      setPdfInfo(null);
      const isPasswordErr =
        err instanceof Error &&
        (err.name === "PasswordException" || err.message.toLowerCase().includes("password"));
      if (isPasswordErr) {
        setError("PDF dilindungi kata sandi dan tidak dapat diekstrak.");
      } else {
        setError(err instanceof Error ? err.message : String(err));
      }
    } finally {
      setLoadingInput(false);
    }
  }

  async function handlePickInput(appendImages = false) {
    if (converting || loadingInput) return;
    setError(null);
    try {
      const chosen = await open({
        multiple: true,
        title: appendImages ? "Tambah Gambar Lokal" : "Pilih Gambar atau PDF",
        filters: appendImages
          ? [{ name: "Gambar", extensions: ["jpg", "jpeg", "png", "webp", "bmp", "ico"] }]
          : [
              {
                name: "Gambar & PDF",
                extensions: ["jpg", "jpeg", "png", "webp", "bmp", "ico", "pdf"],
              },
            ],
      });
      if (!chosen) return;
      const list = Array.isArray(chosen) ? chosen : [chosen];
      if (list.length === 0) return;

      const pdfPaths = list.filter((p) => p.toLowerCase().endsWith(".pdf"));
      const imgPaths = list.filter((p) => !p.toLowerCase().endsWith(".pdf"));

      if (pdfPaths.length > 0 && (imgPaths.length > 0 || appendImages)) {
        setError("Tidak dapat mencampur file PDF dan gambar sekaligus. Pilih salah satu jenis.");
        return;
      }
      if (pdfPaths.length > 1) {
        setError("Pilih hanya 1 file PDF dalam satu waktu.");
        return;
      }

      if (pdfPaths.length === 1) {
        await inspectSelectedPdf(pdfPaths[0]);
        return;
      }

      const infos = await invoke<LocalFileInfo[]>("inspect_local_files", { paths: imgPaths });
      setPdfInfo(null);
      setExportFolder(null);
      setSavedPaths([]);
      setFiles((prev) => {
        const base = appendImages ? prev : [];
        const seen = new Set(base.map((item) => item.path));
        const next = [...base];
        for (const item of infos) {
          if (!seen.has(item.path)) {
            next.push(item);
            seen.add(item.path);
          }
        }
        if (next.length > 0) {
          setImageFormat((curr) =>
            next.length === 1 && getNormalizedExt(next[0].name) === curr
              ? pickDefaultImageTarget(next)
              : !appendImages
                ? pickDefaultImageTarget(next)
                : curr
          );
        }
        return next;
      });
    } catch (err) {
      setError(typeof err === "string" ? err : String(err));
    }
  }

  function moveFile(index: number, delta: -1 | 1) {
    if (converting) return;
    const target = index + delta;
    if (target < 0 || target >= files.length) return;
    setFiles((prev) => {
      const next = [...prev];
      const [moved] = next.splice(index, 1);
      next.splice(target, 0, moved);
      return next;
    });
  }

  function handleRemove(path: string) {
    if (converting) return;
    setFiles((prev) => {
      const next = prev.filter((item) => item.path !== path);
      if (next.length === 1 && getNormalizedExt(next[0].name) === imageFormat) {
        setImageFormat(pickDefaultImageTarget(next));
      }
      return next;
    });
  }

  function handleClear() {
    if (converting || loadingInput) return;
    setFiles([]);
    setPdfInfo(null);
    setSavedPaths([]);
    setExportFolder(null);
    setPdfProgress(null);
    setError(null);
  }

  async function handleConvertImages() {
    if (files.length === 0 || converting) return;
    setConverting(true);
    setError(null);
    setSavedPaths([]);
    setExportFolder(null);

    try {
      const outputs = await invoke<string[]>("convert_images", {
        inputPaths: files.map((f) => f.path),
        format: imageFormat,
      });
      setSavedPaths(outputs);
    } catch (err) {
      setError(typeof err === "string" ? err : String(err));
    } finally {
      setConverting(false);
    }
  }

  async function handleExtractPdf() {
    if (!pdfInfo || converting) return;
    cancelPdfRef.current = false;
    setConverting(true);
    setError(null);
    setSavedPaths([]);
    setExportFolder(null);
    setPdfProgress({ current: 0, total: pdfInfo.pageCount });

    let doc: pdfjsLib.PDFDocumentProxy | null = null;
    try {
      const rawBytes = await invoke<number[]>("read_pdf_bytes", { path: pdfInfo.path });
      const loadingTask = pdfjsLib.getDocument({ data: new Uint8Array(rawBytes) });
      doc = await loadingTask.promise;

      const pageCount = doc.numPages;
      if (pageCount > MAX_PDF_PAGES) {
        throw new Error(`PDF melebihi batas ${MAX_PDF_PAGES} halaman.`);
      }

      const targetDir = await invoke<string>("prepare_pdf_export_dir", {
        pdfPath: pdfInfo.path,
        pageCount,
      });

      const scale = pdfDpi / 72;
      const saved: string[] = [];

      for (let pageNo = 1; pageNo <= pageCount; pageNo++) {
        if (cancelPdfRef.current) {
          throw new Error("Ekstraksi PDF dibatalkan oleh pengguna.");
        }
        setPdfProgress({ current: pageNo, total: pageCount });

        const page = await doc.getPage(pageNo);
        const viewport = page.getViewport({ scale });
        const canvas = document.createElement("canvas");
        canvas.width = Math.max(1, Math.ceil(viewport.width));
        canvas.height = Math.max(1, Math.ceil(viewport.height));

        try {
          const ctx = canvas.getContext("2d");
          if (!ctx) {
            throw new Error("Gagal membuat konteks canvas untuk merender PDF.");
          }
          await page.render({ canvasContext: ctx, viewport }).promise;
          const bytes = await canvasToBytes(canvas, pdfExtractFormat);
          const outPath = await invoke<string>("save_rendered_pdf_page", {
            exportDir: targetDir,
            pageNumber: pageNo,
            format: pdfExtractFormat,
            data: Array.from(bytes),
          });
          saved.push(outPath);
        } finally {
          canvas.width = 0;
          canvas.height = 0;
          page.cleanup();
        }
      }

      if (pageCount > 1) {
        setExportFolder(targetDir);
      } else {
        setSavedPaths(saved);
      }
    } catch (err) {
      const isPasswordErr =
        err instanceof Error &&
        (err.name === "PasswordException" || err.message.toLowerCase().includes("password"));
      setError(
        isPasswordErr
          ? "PDF dilindungi kata sandi dan tidak dapat diekstrak."
          : err instanceof Error
            ? err.message
            : String(err)
      );
    } finally {
      if (doc) {
        await doc.destroy();
      }
      setConverting(false);
      setPdfProgress(null);
    }
  }

  const singleSrcExt = files.length === 1 ? getNormalizedExt(files[0].name) : null;
  const isSingleSameFormat = Boolean(singleSrcExt && singleSrcExt === imageFormat);

  const pdfPct =
    pdfProgress && pdfProgress.total > 0
      ? Math.round((pdfProgress.current / pdfProgress.total) * 100)
      : null;

  return (
    <>
      <div className="page-header">
        <div>
          <h2 className="page-title">Gambar &amp; PDF Dua Arah</h2>
          <p className="page-desc">
            Konversi antarformat gambar, gabung ke PDF, atau ekstrak halaman PDF ke gambar secara
            lokal.
          </p>
        </div>
        <span className="offline-badge">100% Offline</span>
      </div>

      <section className="card main-card" style={{ marginTop: "14px" }}>
        <div className="dropzone-card">
          <div className="dropzone-copy">
            <span className="dropzone-title">
              {pdfInfo
                ? pdfInfo.name
                : files.length > 0
                  ? `${files.length} gambar terpilih`
                  : "Pilih file gambar atau satu dokumen PDF"}
            </span>
            <span className="dropzone-hint">
              {loadingInput
                ? "Membaca struktur dokumen PDF..."
                : "Gambar: JPG, PNG, WEBP, BMP, ICO (multi-pilih) • PDF: maks 50 MB / 50 halaman"}
            </span>
          </div>

          <div className="action-buttons">
            {files.length > 0 && (
              <button
                type="button"
                className="btn-secondary"
                onClick={() => void handlePickInput(true)}
                disabled={converting || loadingInput}
              >
                Tambah Gambar
              </button>
            )}
            {(files.length > 0 || pdfInfo) && (
              <button
                type="button"
                className="btn-ghost"
                onClick={handleClear}
                disabled={converting || loadingInput}
              >
                Bersihkan
              </button>
            )}
            <button
              type="button"
              className="btn-secondary"
              onClick={() => void handlePickInput(false)}
              disabled={converting || loadingInput}
            >
              {loadingInput ? "Memuat..." : "Pilih Gambar atau PDF"}
            </button>
          </div>
        </div>

        {files.length > 0 && (
          <>
            <ul className="selected-file-list" aria-label="Urutan gambar terpilih">
              {files.map((file, idx) => (
                <li key={file.path} className="selected-file-item">
                  <div className="selected-file-meta">
                    <span className="muted-mono">{idx + 1}.</span>
                    <span className="file-pill-name" title={file.name}>
                      {file.name}
                    </span>
                    <span className="muted-mono">{formatBytes(file.size_bytes)}</span>
                  </div>
                  <div className="order-actions">
                    <button
                      type="button"
                      className="btn-ghost btn-sm"
                      onClick={() => moveFile(idx, -1)}
                      disabled={converting || idx === 0}
                      aria-label={`Naikkan ${file.name}`}
                    >
                      Naik
                    </button>
                    <button
                      type="button"
                      className="btn-ghost btn-sm"
                      onClick={() => moveFile(idx, 1)}
                      disabled={converting || idx === files.length - 1}
                      aria-label={`Turunkan ${file.name}`}
                    >
                      Turun
                    </button>
                    <button
                      type="button"
                      className="btn-ghost btn-sm"
                      onClick={() => handleRemove(file.path)}
                      disabled={converting}
                      aria-label={`Hapus ${file.name}`}
                    >
                      Hapus
                    </button>
                  </div>
                </li>
              ))}
            </ul>

            <div className="format-section">
              <div className="format-section-label">Ubah Format Gambar</div>
              <div className="format-grid" role="radiogroup" aria-label="Pilih format gambar">
                {IMAGE_TARGETS.map((item) => {
                  const isOrigin = singleSrcExt === item.value;
                  return (
                    <button
                      key={item.value}
                      type="button"
                      role="radio"
                      aria-checked={imageFormat === item.value}
                      className={`format-chip ${imageFormat === item.value ? "active" : ""}`}
                      onClick={() => setImageFormat(item.value)}
                      disabled={converting || isOrigin}
                    >
                      <span>{item.label}</span>
                      {isOrigin && <span className="format-chip-origin">Format asal</span>}
                    </button>
                  );
                })}
              </div>
            </div>

            <div className="format-section">
              <div className="format-section-label">Gabungkan ke Dokumen</div>
              <div className="format-grid" role="radiogroup" aria-label="Gabungkan ke PDF">
                <button
                  type="button"
                  role="radio"
                  aria-checked={imageFormat === "pdf"}
                  className={`format-chip ${imageFormat === "pdf" ? "active" : ""}`}
                  onClick={() => setImageFormat("pdf")}
                  disabled={converting}
                >
                  <span>PDF</span>
                </button>
              </div>
            </div>

            <div className="controls-row">
              <span className="field-hint">
                {imageFormat === "pdf"
                  ? "Setiap gambar disusun sesuai urutan di atas menjadi 1 halaman PDF."
                  : imageFormat === "ico"
                    ? "Ukuran di atas 256×256 px otomatis disesuaikan dengan rasio terjaga."
                    : "Hasil disimpan ke Downloads tanpa menimpa file yang sudah ada."}
              </span>
              <button
                type="button"
                className="btn-primary"
                onClick={() => void handleConvertImages()}
                disabled={converting || isSingleSameFormat}
              >
                {converting
                  ? "Memproses..."
                  : imageFormat === "pdf" && files.length > 1
                    ? `Gabung ${files.length} Gambar ke PDF`
                    : `Konversi ke ${imageFormat.toUpperCase()}`}
              </button>
            </div>
          </>
        )}

        {pdfInfo && (
          <>
            <div className="convert-flow-bar">
              <div className="flow-side">
                <span className="flow-badge flow-badge-origin">
                  PDF &middot; {pdfInfo.pageCount} halaman
                </span>
                <span className="file-pill-name" title={pdfInfo.name}>
                  {pdfInfo.name}
                </span>
                <span className="muted-mono">{formatBytes(pdfInfo.sizeBytes)}</span>
              </div>
              <span className="flow-arrow" aria-hidden="true">
                &rarr;
              </span>
              <span className="flow-badge flow-badge-target">
                {pdfExtractFormat.toUpperCase()} ({pdfDpi} DPI)
              </span>
            </div>

            <div className="format-section">
              <div className="format-section-label">Ekstrak Halaman ke Gambar</div>
              <div className="format-grid" role="radiogroup" aria-label="Pilih format gambar hasil">
                {PDF_IMAGE_TARGETS.map((item) => (
                  <button
                    key={item.value}
                    type="button"
                    role="radio"
                    aria-checked={pdfExtractFormat === item.value}
                    className={`format-chip ${pdfExtractFormat === item.value ? "active" : ""}`}
                    onClick={() => setPdfExtractFormat(item.value)}
                    disabled={converting}
                  >
                    <span>{item.label}</span>
                  </button>
                ))}
              </div>
            </div>

            <div className="controls-row">
              <div className="format-group" role="radiogroup" aria-label="Pilih kualitas render PDF">
                <button
                  type="button"
                  role="radio"
                  aria-checked={pdfDpi === 150}
                  className={`format-btn ${pdfDpi === 150 ? "active" : ""}`}
                  onClick={() => setPdfDpi(150)}
                  disabled={converting}
                >
                  Standar 150 DPI
                </button>
                <button
                  type="button"
                  role="radio"
                  aria-checked={pdfDpi === 200}
                  className={`format-btn ${pdfDpi === 200 ? "active" : ""}`}
                  onClick={() => setPdfDpi(200)}
                  disabled={converting}
                >
                  Tajam 200 DPI
                </button>
              </div>

              <div className="action-buttons">
                {converting && (
                  <button
                    type="button"
                    className="btn-danger"
                    onClick={() => {
                      cancelPdfRef.current = true;
                    }}
                  >
                    Batal
                  </button>
                )}
                <button
                  type="button"
                  className="btn-primary"
                  onClick={() => void handleExtractPdf()}
                  disabled={converting}
                >
                  {converting
                    ? "Mengekstrak..."
                    : `Ekstrak ${pdfInfo.pageCount} Halaman ke ${pdfExtractFormat.toUpperCase()}`}
                </button>
              </div>
            </div>

            {converting && pdfProgress && (
              <div className="progress-box" aria-live="polite">
                <div className="progress-track">
                  <div className="progress-fill" style={{ width: `${pdfPct ?? 0}%` }} />
                </div>
                <div className="progress-meta">
                  <span>
                    Merender halaman {pdfProgress.current} dari {pdfProgress.total}...
                  </span>
                  <span className="muted-mono">{pdfPct ?? 0}%</span>
                </div>
              </div>
            )}
          </>
        )}

        {exportFolder && (
          <div className="alert-success">
            <strong>Semua halaman PDF berhasil diekstrak ke folder Downloads:</strong>
            <code className="saved-path">{exportFolder}</code>
          </div>
        )}

        {savedPaths.length > 0 && (
          <div className="alert-success">
            <strong>
              {savedPaths.length === 1
                ? "Berhasil disimpan ke Downloads:"
                : `${savedPaths.length} file berhasil disimpan ke Downloads:`}
            </strong>
            {savedPaths.map((out) => (
              <code key={out} className="saved-path">
                {out}
              </code>
            ))}
          </div>
        )}

        {error && (
          <div className="alert-error">
            <p>{error}</p>
          </div>
        )}
      </section>
    </>
  );
}
