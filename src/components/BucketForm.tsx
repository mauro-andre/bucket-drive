import { useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { api } from "../api";
import type { AddBucketPayload, Bucket } from "../types";

const PROVIDERS = ["AWS", "Hetzner", "DigitalOcean", "Wasabi", "MinIO", "Other"];

const ENDPOINT_HINTS: Record<string, string> = {
  AWS: "(vazio — usa o endpoint padrão da AWS)",
  Hetzner: "https://fsn1.your-objectstorage.com",
  DigitalOcean: "https://nyc3.digitaloceanspaces.com",
  Wasabi: "https://s3.sa-east-1.wasabisys.com",
  MinIO: "http://localhost:9000",
  Other: "https://s3.example.com",
};

export default function BucketForm({
  onClose,
  onAdded,
}: {
  onClose: () => void;
  onAdded: (b: Bucket) => void;
}) {
  const [form, setForm] = useState<AddBucketPayload>({
    name: "",
    provider: "AWS",
    region: "sa-east-1",
    endpoint: "",
    bucket: "",
    accessKey: "",
    secretKey: "",
    localPath: "",
  });
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const set = (k: keyof AddBucketPayload) => (e: React.ChangeEvent<HTMLInputElement | HTMLSelectElement>) =>
    setForm((f) => ({ ...f, [k]: e.target.value }));

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      const bucket = await api.addBucket(form);
      onAdded(bucket);
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }

  const input =
    "w-full rounded-lg border border-zinc-700 bg-zinc-900 px-3 py-2 text-sm text-zinc-100 placeholder-zinc-500 outline-none focus:border-blue-500";
  const label = "mb-1 block text-xs font-medium text-zinc-400";

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4" onClick={onClose}>
      <form
        onSubmit={submit}
        onClick={(e) => e.stopPropagation()}
        className="max-h-[90vh] w-full max-w-lg overflow-y-auto rounded-2xl border border-zinc-800 bg-zinc-950 p-6 shadow-2xl"
      >
        <h2 className="mb-4 text-lg font-semibold text-zinc-100">Adicionar bucket S3</h2>

        <div className="grid grid-cols-2 gap-4">
          <div className="col-span-2">
            <label className={label}>Nome de exibição</label>
            <input className={input} value={form.name} onChange={set("name")} placeholder="Meus documentos" required />
          </div>
          <div>
            <label className={label}>Provider</label>
            <select className={input} value={form.provider} onChange={set("provider")}>
              {PROVIDERS.map((p) => (
                <option key={p}>{p}</option>
              ))}
            </select>
          </div>
          <div>
            <label className={label}>Região</label>
            <input className={input} value={form.region} onChange={set("region")} placeholder="sa-east-1" />
          </div>
          <div className="col-span-2">
            <label className={label}>Endpoint</label>
            <input className={input} value={form.endpoint} onChange={set("endpoint")} placeholder={ENDPOINT_HINTS[form.provider]} />
          </div>
          <div className="col-span-2">
            <label className={label}>Bucket</label>
            <input className={input} value={form.bucket} onChange={set("bucket")} placeholder="mauro-documentos" required />
          </div>
          <div className="col-span-2">
            <label className={label}>Pasta local (raiz deste bucket)</label>
            <div className="flex gap-2">
              <input
                className={input}
                value={form.localPath}
                onChange={set("localPath")}
                placeholder={`vazio = ~/BucketDrive/${form.name || "<nome>"}`}
              />
              <button
                type="button"
                onClick={async () => {
                  const sel = await open({ directory: true, multiple: false, title: "Escolher pasta local do bucket" });
                  if (typeof sel === "string") setForm((f) => ({ ...f, localPath: sel }));
                }}
                className="shrink-0 rounded-lg border border-zinc-700 px-3 py-2 text-sm text-zinc-300 hover:bg-zinc-800"
              >
                Escolher…
              </button>
            </div>
            <p className="mt-1 text-xs text-zinc-500">
              Qualquer pasta serve — a estrutura do bucket fica dentro dela. Se já tiver arquivos, o primeiro sync
              faz merge pelo mais recente.
            </p>
          </div>
          <div className="col-span-2">
            <label className={label}>Access key</label>
            <input className={input} value={form.accessKey} onChange={set("accessKey")} autoComplete="off" required />
          </div>
          <div className="col-span-2">
            <label className={label}>Secret key</label>
            <input
              className={input}
              type="password"
              value={form.secretKey}
              onChange={set("secretKey")}
              autoComplete="new-password"
              required
            />
            <p className="mt-1 text-xs text-zinc-500">
              Guardada no keyring do sistema (KWallet). Nunca vai para logs, argv ou disco em texto claro.
            </p>
          </div>
        </div>

        {error && (
          <pre className="mt-4 max-h-40 overflow-y-auto whitespace-pre-wrap rounded-lg border border-red-500/30 bg-red-500/10 p-3 text-xs text-red-400">
            {error}
          </pre>
        )}

        <div className="mt-6 flex justify-end gap-3">
          <button type="button" onClick={onClose} className="rounded-lg px-4 py-2 text-sm text-zinc-400 hover:bg-zinc-800">
            Cancelar
          </button>
          <button
            type="submit"
            disabled={busy}
            className="rounded-lg bg-blue-600 px-4 py-2 text-sm font-medium text-white hover:bg-blue-500 disabled:opacity-50"
          >
            {busy ? "Testando conexão…" : "Testar e adicionar"}
          </button>
        </div>
      </form>
    </div>
  );
}