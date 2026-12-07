// What the core answers the apps' questions (`keep ia …`, `keep host …`): its JSON, whatever came of it, and the exit
// code the app read it with. Shared by the Windows app (its own core) and the Android one (the core of the computer).

export interface CoreAnswer {
  versao: number;
  ok?: boolean;
  motivo?: string;
  detalhe?: string;
  _saida: number;
  [field: string]: unknown;
}
