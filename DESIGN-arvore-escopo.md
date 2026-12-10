# Design — Árvore navegável com escopo por nó (modelo definitivo)

> Status: IMPLEMENTADO (backend + frontend). Mecânica validada em testes locais
> (bisync local↔local e mount com backend local, rclone 1.73.5):
> - T1 resync folder-scope copia só arquivos diretos ✅
> - T2 subpasta criada local → ignorada (não sobe/não apaga); arquivo solto sobe ✅
> - T3 subpasta criada no remoto → não desce ✅
> - T4 exclusão de arquivo solto propaga; subpastas intactas ✅
> - Mount folder-scope esconde diretórios pré-existentes no remoto ✅
> - Quirk conhecido: diretório criado ATRAVÉS de um mount folder-scope fica visível
>   na sessão atual (entrada no cache VFS); em um novo mount, fica invisível.
> Substitui a entrada especial "(raiz)" por um modelo geral: qualquer nó (inclusive
> a raiz) tem escopo "só esta pasta" ou "+ subpastas".

## 1. Modelo de dados (implementado)

Presença da entrada no mapa `folders` = ativo. `scope: folder|subtree` (default subtree
na migração do formato legado `{enabled, mode}`). Chave = relpath (`.` = raiz).

```jsonc
// config.json — por bucket
"folders": {
  ".":                  { "mode": "sync",  "scope": "folder"  },  // raiz: só arquivos soltos
  "Documentos":         { "mode": "sync",  "scope": "subtree" },
  "Documentos/IRPF":    { "mode": "sync",  "scope": "subtree" },  // exemplo: nó profundo
  "Photos":             { "mode": "mount", "scope": "subtree" }
}
```

- Chave = caminho relativo no bucket (`.` = raiz). Presença da entrada = ativo.
  (Migração: entradas atuais `{enabled:true, mode}` → `{mode, scope:"subtree"}`;
  `enabled:false` → remover entrada; raiz atual → subtree, semântica preservada.)
- `scope: folder` = só os arquivos DIRETOS deste nível; subpastas invisíveis ao par.
- `scope: subtree` = pasta + tudo abaixo (comportamento atual).

## 2. Regras de cobertura (gerais, sem exceção)

R1. Nó ativo com `scope:subtree` **cobre todos os descendentes** → descendentes não
    podem ativar (UI desabilita: "coberto por X"; backend rejeita).
R2. Nó ativo com `scope:folder` **não cobre descendentes** → filhos podem ter
    configuração própria (qualquer escopo/modo).
R3. Ativar um nó `subtree` com descendentes ativos → **desativa os descendentes**
    atomicamente, com confirmação na UI listando o que será desativado.
R4. **Mount não pode ter descendentes ativos** (restrição FUSE, não negociável):
    o mount substitui a visão do diretório; um par filho escrevendo dentro quebraria.
    - `mount+subtree`: R1 já cobre → descendentes desativados via R3.
    - `mount+folder` com descendentes ativos → **bloqueado** com mensagem clara
      (desativar os filhos primeiro é decisão do usuário, não automática).
R5. Sync `folder` com descendentes ativos (sync ou mount) → **permitido**:
    filtros excluem diretórios dos dois lados; o par nem enxerga os filhos.

## 3. Mecânica rclone por escopo

- `subtree`: bisync/mount recursivos de hoje (`--create-empty-src-dirs` no bisync).
- `folder`: filtros em TODA invocação do par (bisync e mount):
  `--filter "- **/" --filter "+ /*" --filter "- **"`
  (exclui diretórios em qualquer profundidade → inclui só arquivos diretos → exclui o resto).
  Bisync: `--create-empty-src-dirs` OFF. Mount: diretórios somem da listagem.
  ⚠ Validar empiricamente a sintaxe/ordem dos filtros no rclone 1.73 (plano de teste abaixo).
- Baseline (`--resync`) por par, registrado em baselines.json (chave bucketId/relpath).
  Modo do resync: local sem arquivos → `path2` (remoto vence); senão `newer` (merge).
  **Scope-aware**: para `folder`, "local vazio" = sem arquivos DIRETOS (diretórios
  de pares filhos não contam).
- **Mudança de escopo ou de modo invalida o baseline** do nó → re-resync seguro.

## 4. Conversões perigosas (pontas amarradas)

C1. **sync → mount**: mount exige mountpoint vazio. Se a pasta local tem a cópia
    completa do sync → erro explícito + orientação ("esvazie a pasta local; os dados
    estão seguros no bucket"). Automatizar o wipe fica para depois (exige garantia
    de sync idle+concluído).
C2. **mount → sync**: PERIGO real — o cache VFS pode ter arquivo PARCIAL (aberto e
    não baixado por inteiro). Subir isso sobrescreveria o remoto com lixo.
    Resolução: desmontar LIMPO (SIGTERM → rclone faz flush dos uploads pendentes)
    → **apagar o conteúdo local** (é só cache; o remoto é a verdade) → baseline
    `path2` (re-baixa do bucket). Com confirmação na UI: "a pasta local será
    recriada a partir do bucket".
C3. **folder ↔ subtree** (mesmo modo sync): limpa baseline → re-resync `newer`
    (merge seguro; arquivos idênticos dos dois lados não transferem).

## 5. Watcher

- `subtree`: RecursiveMode::Recursive (como hoje).
- `folder`: **NonRecursive** + match de evento só se `event.path.parent() == raiz do nó`
  (evento dentro de subpasta não dispara bisync).
- Supressão de feedback (busy + cooldown 3s) por chave, como hoje.
- Poll/ciclo agregado: inalterado (dispara todos os nós sync, ambos os escopos;
  1 notificação resumida só com mudanças).

## 6. UI

- Árvore de pastas (sem arquivos), expansão lazy: `list_folders(bucketId, subpath)`
  por nível, unindo remoto ∪ local ∪ config (badges de origem como hoje).
- Chevron sempre visível; expandir nível vazio mostra "sem subpastas".
- **Controle por nó: seletor único de 5 opções** (proposta):
  `Não sincronizar` / `Sync — só esta pasta` / `Sync — com subpastas` /
  `Mount — só esta pasta` / `Mount — com subpastas`.
  Uma decisão por nó; estados inválidos impossíveis de combinar.
- Nó coberto/bloqueado: seletor desabilitado + motivo no tooltip
  ("coberto por Documentos (+ subpastas)" / "dentro do mount Photos" /
  "mount não pode ter pastas ativas dentro — desative os filhos").
- Status badge + última sync + botão "Sincronizar" (nós sync) por linha.
- Raiz = primeiro nó, mesmos controles, rótulo "(raiz)". Sem caixa especial.
- Dica de arquivos soltos: contagem por nó expandido (lsf --files-only, opcional)
  e a caixa âmbar da raiz mantida inicialmente.
- Confirmações: R3 (lista descendentes a desativar), C2 (recriar local do bucket),
  sync-subtree na raiz (aviso "baixa o bucket inteiro").

## 7. Backend — comandos

- `list_folders(bucketId, subpath)` → `{ dirs: [{name, relpath, remoteExists,
  localExists, setting, status, coveredBy, hasActiveDescendants}], filesCount }`.
  `coveredBy`/`hasActiveDescendants` computados no backend (fonte da verdade).
- `set_folder(bucketId, relpath, option)` com option = off | sync-folder |
  sync-subtree | mount-folder | mount-subtree:
  valida R1–R5, aplica R3 atomicamente, invalida baseline em mudança de
  escopo/modo, aplica C1/C2, salva config, reconcilia. Retorna descendentes
  desativados (para toast na UI).
- Engine: workers por chave (como hoje) + escopo nos args do bisync/mount +
  watcher scope-aware + resync scope-aware. Reconcile revalida cobertura
  (defense in depth).

## 8. Plano de teste (dados descartáveis, bucket/pasta de teste)

T1. folder-sync: arquivo solto sobe/desce; exclusão propaga.
T2. folder-sync: criar subpasta local → NÃO sobe, NÃO apaga; criar no remoto → NÃO desce.
T3. folder-sync: watcher não dispara com evento dentro de subpasta.
T4. nó filho sob pai folder-sync: ambos funcionam sem interferência.
T5. subtree cobre descendentes (UI + backend rejeitam).
T6. mount-folder: listagem sem diretórios; mount com descendentes ativos bloqueado.
T7. conversões C1/C2/C3 (incl. arquivo parcial no cache VFS antes de mount→sync).
T8. ciclo de poll: 1 notificação agregada, silêncio sem mudanças.
T9. migração da config atual sem perda de comportamento.

## 9. Fora de escopo (explicitamente)

- Seleção de arquivos individuais (só pastas).
- Auto-wipe no sync→mount (C1 manual por enquanto).
- Rastreamento de rename de pasta (vira nó novo + nó órfão na config).
- Dois buckets com mesmo local_path (hazard pré-existente, aviso futuro).