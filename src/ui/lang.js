'use strict';
// The page is written in Portuguese. For any other language, t() looks up the
// English text here, both for the page and for what the driver answers.

const portuguese = document.documentElement.lang === 'pt-BR';
window.untranslated = new Set(); // the tests expect it to stay empty

const ENGLISH = {
  'Configurações do tablet MX002': 'MX002 tablet settings',
  'Atalhos, sensibilidade da caneta e mapeamento de tela do driver do tablet MX002.': 'Shortcuts, pen sensitivity and screen mapping for the MX002 tablet driver.',
  'Tema da página': 'Page theme',
  'Automático': 'Automatic',
  'Claro': 'Light',
  'Escuro': 'Dark',
  'Ao salvar, as mudanças vão para': 'Saving writes your changes to',
  'Carregando as configurações': 'Loading the settings',

  'Driver': 'Driver',
  'O sistema pede a sua senha para instalar ou remover.': 'The system asks for your password to install or remove it.',
  'Instalar': 'Install',
  'Reinstalar': 'Reinstall',
  'Trocar pela versão {0}': 'Switch to version {0}',
  'Desinstalar': 'Uninstall',
  'Ao desinstalar, apagar também a configuração': 'When uninstalling, also delete the configuration',
  'A versão {0} está instalada.': 'Version {0} is installed.',
  'O driver não está instalado neste computador.': 'The driver is not installed on this computer.',
  'Aguardando a autorização do sistema': 'Waiting for the system to authorize it',
  'Apagar o driver e todas as suas configurações?': 'Delete the driver and all of its settings?',
  'Driver instalado.': 'Driver installed.',
  'Driver instalado. Saia da sessão e entre de novo para ele começar a funcionar.': 'Driver installed. Log out and back in for it to start working.',
  'Driver removido. A configuração foi mantida.': 'Driver removed. The configuration was kept.',
  'Driver e configuração removidos.': 'Driver and configuration removed.',
  'A autorização foi cancelada ou negada. Nada mudou.': 'The authorization was cancelled or denied. Nothing changed.',

  'Botões do tablet': 'Tablet buttons',
  'Grave um atalho ou digite até quatro teclas unidas por +. Deixe o campo vazio para desligar o botão.': 'Record a shortcut or type up to four keys joined by +. Leave the field empty to turn the button off.',
  'Botão': 'Button',
  'Gravar': 'Record',
  'Gravar teclas: {0}': 'Record keys: {0}',
  'Aperte': 'Press',

  'Caneta': 'Pen',
  'Primeiro botão da caneta': 'First pen button',
  'Segundo botão da caneta': 'Second pen button',
  'Pressão necessária para desenhar': 'Pressure needed to draw',
  'Força do traço': 'Stroke strength',
  'Calibração': 'Calibration',
  'Leitura bruta com a caneta levantada': 'Raw reading with the pen lifted',
  'A caneta desenha quando a leitura bruta fica abaixo de {0}. O traço mais forte chega a {1}.': 'The pen draws when the raw reading falls below {0}. The strongest stroke reaches {1}.',
  'A caneta não desenha com estes valores. Deixe a pressão necessária abaixo de {0}.': 'The pen does not draw with these values. Keep the pressure needed below {0}.',

  'Mapeamento de tela': 'Screen mapping',
  'A parte destacada do tablet controla a parte destacada da área de trabalho.': 'The highlighted part of the tablet controls the highlighted part of the desktop.',
  'Área ativa do tablet': 'Active area of the tablet',
  'Tablet': 'Tablet',
  'Tela alcançada pela caneta': 'Screen the pen reaches',
  'Área de trabalho': 'Desktop',
  'Usar uma tela conectada': 'Use a connected screen',
  'Procurando telas conectadas': 'Looking for connected screens',
  'O xrandr não encontrou telas. Digite os tamanhos em "Medidas exatas".': 'xrandr found no screens. Type the sizes under "Exact measurements".',
  'Todas as telas': 'All screens',
  '{0}, {1} por {2}': '{0}, {1} by {2}',
  'Trocar os eixos': 'Swap the axes',
  'Inverter esquerda e direita': 'Flip left and right',
  'Inverter cima e baixo': 'Flip top and bottom',
  'Medidas exatas': 'Exact measurements',
  'Área do tablet, em unidades brutas de 0 a 4096': 'Tablet area, in raw units from 0 to 4096',
  'Esquerda,Topo,Direita,Base': 'Left,Top,Right,Bottom',
  'Área de trabalho inteira, em pixels': 'Whole desktop, in pixels',
  'Largura,Altura': 'Width,Height',
  'Tela da caneta, em pixels': 'Pen screen, in pixels',
  'Largura,Altura,A partir da esquerda,A partir do topo': 'Width,Height,From the left,From the top',

  'Faixa de atalhos': 'Shortcut strip',
  'A faixa impressa no tablet se divide em 10 zonas. Tocar em uma zona envia as teclas dela em vez de desenhar.': 'The strip printed on the tablet is split into 10 zones. Touching a zone sends its keys instead of drawing.',
  'Usar a faixa': 'Use the strip',
  'Zona': 'Zone',
  'Posição da faixa': 'Strip position',
  'Área da faixa, em unidades brutas de 0 a 4096': 'Strip area, in raw units from 0 to 4096',

  'Repetição de teclas': 'Key repeat',
  'Vale enquanto um botão do tablet está pressionado. Com 0 repetições por segundo, ela fica desligada.': 'Applies while a tablet button is held. With 0 repeats per second, it is off.',
  'Espera antes de repetir, em milissegundos': 'Delay before repeating, in milliseconds',
  'Repetições por segundo': 'Repeats per second',

  'Restaurar padrões': 'Restore defaults',
  'Desfazer': 'Undo',
  'Descartar mudanças': 'Discard changes',
  'Salvar': 'Save',
  'Salvando': 'Saving',
  '{0} mudança não salva': '{0} unsaved change',
  '{0} mudanças não salvas': '{0} unsaved changes',
  'Nenhuma mudança para salvar': 'No changes to save',
  'Mudanças descartadas.': 'Changes discarded.',
  'Padrões preenchidos. Salve para mantê-los.': 'Defaults filled in. Save to keep them.',
  'Salvo. Inicie ou reinicie o driver para usar as novas configurações.': 'Saved. Start or restart the driver to use the new settings.',
  'Salvo. O driver reiniciou com as novas configurações.': 'Saved. The driver restarted with the new settings.',
  'Salvo, mas o driver não reiniciou. Veja: systemctl --user status mx002': 'Saved, but the driver did not restart. See: systemctl --user status mx002',

  'Erro: {0}': 'Error: {0}',
  'Use um número inteiro de {0} a {1}.': 'Use a whole number from {0} to {1}.',
  '"{0}" não é o nome de uma tecla. Escolha uma da lista ou grave o atalho.': '"{0}" is not a key name. Pick one from the list or record the shortcut.',
  'Use no máximo quatro teclas.': 'Use at most four keys.',
  'A direita deve ser maior que a esquerda, e a base maior que o topo.': 'Right must be greater than left, and bottom greater than top.',
  'A tela precisa caber na área de trabalho de {0} por {1}.': 'The screen must fit in the {0} by {1} desktop.',
  'Defina as teclas de pelo menos uma zona ou desligue a faixa.': 'Set the keys of at least one zone or turn the strip off.',
  'Corrija {0} campo antes de salvar.': 'Fix {0} field before saving.',
  'Corrija {0} campos antes de salvar.': 'Fix {0} fields before saving.',
  'A página perdeu o servidor. Rode mx002 --configure de novo.': 'The page lost its server. Run mx002 --configure again.',
  'Não foi possível carregar as configurações. {0}': 'Could not load the settings. {0}',
};

/** Answers from the driver that carry a detail. */
const ENGLISH_ANSWERS = [
  [/^Não foi possível pedir a senha: /, 'Could not ask for the password: '],
  [/^Não foi possível concluir: /, 'Could not finish: '],
  [/^Não foi possível gravar /, 'Could not write '],
  [/^O arquivo passaria de (\d+) bytes\.$/, 'The file would be larger than $1 bytes.'],
];

/** The configuration parser reports in English, as it does on the terminal. */
const PORTUGUESE_ERRORS = [
  [/^line (\d+): /, 'linha $1: '],
  [/unknown setting: /, 'opção desconhecida: '],
  [/unknown key: (.*) \(see --list-keys\)/, 'tecla desconhecida: $1'],
  [/expected 'key = value'/, "esperado 'opção = valor'"],
  [/invalid (?:index|number|boolean): /, 'valor inválido: '],
  [/out of range (.*)\.\.(.*)/, 'fora do intervalo de $1 a $2'],
  [/at most (\d+) keys per combination/, 'no máximo $1 teclas por combinação'],
];

function t(text, ...details) {
  if (!portuguese && !Object.hasOwn(ENGLISH, text)) untranslated.add(text);
  const found = portuguese ? text : ENGLISH[text] ?? text;
  return found.replace(/\{(\d)\}/g, (_, n) => details[n]);
}

/** Translate an answer from the driver. */
function translate(message) {
  if (!portuguese && Object.hasOwn(ENGLISH, message)) return ENGLISH[message];
  return (portuguese ? PORTUGUESE_ERRORS : ENGLISH_ANSWERS)
    .reduce((text, [from, to]) => text.replace(from, to), message);
}

function translatePage() {
  if (portuguese) return;
  const nodes = document.createTreeWalker(document.documentElement, NodeFilter.SHOW_TEXT);
  while (nodes.nextNode()) {
    const node = nodes.currentNode;
    const text = node.data.trim();
    // Names of files and languages, and a lone full stop, stay as they are.
    if (!/\p{L}/u.test(text) || node.parentNode.closest('code, script, noscript, #language')) continue;
    node.data = node.data.replace(text, () => t(text));
  }
  for (const name of ['aria-label', 'data-label', 'data-labels']) {
    for (const node of document.querySelectorAll(`[${name}]`)) node.setAttribute(name, t(node.getAttribute(name)));
  }
  const description = document.querySelector('meta[name=description]');
  description.content = t(description.content);
}
