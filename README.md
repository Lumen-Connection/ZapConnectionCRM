# Zap Connection

CRM de prospecção e captação da Lumen Connection, com o WhatsApp dentro. É um programa de computador para Windows, feito em Rust com egui: não usa navegador, servidor nem conta de usuário.

Gratuito e de código aberto, para quem não quer pagar por um CRM. **[Baixar a versão mais recente](https://github.com/Lumen-Connection/ZapConnectionCRM/releases/latest)**

Na primeira vez, o programa pede o nome da sua empresa. As mensagens e a IA se apresentam com ele, e nada conecta nem é enviado antes disso.

## Usar

1. Baixe o ZIP, extraia e abra `Zap Connection.exe`. O programa não tem assinatura digital, então o Windows pode mostrar um aviso na primeira vez.
2. Informe o nome da sua empresa. Site e oferta são opcionais e podem mudar depois em **Ajustes > Empresa**.
3. Em **Ajustes > WhatsApp**, clique em **Gerar QR code** e leia com o celular em **Aparelhos conectados**.
4. Opcional: em **Ajustes > Lumen AI**, escolha uma IA para escrever e qualificar. O CRM é gratuito, mas cada provedor cobra o uso na sua conta. Há modelos gratuitos no OpenRouter, e o Ollama roda no seu computador.

Para conhecer sem conectar nada, abra com dados fictícios. Nenhuma mensagem sai do computador:

    "Zap Connection.exe" --demo

## O que faz

- **Conversas**: recebe e envia texto e arquivos, mostra quem espera resposta e há quanto tempo.
- **Funil, Agenda e Retornos**: etapas, valores, reuniões e lembretes de cada lead.
- **Campanhas**: busca empresas por segmento e cidade ou importa uma planilha, você aprova a lista e cada primeira mensagem.
- **Leads**: importa e exporta planilhas CSV.
- **Captação**: links do WhatsApp que marcam de onde o lead veio.
- **Lumen AI**: sugere, espera aprovação ou responde sozinha, conforme o ajuste.

## Antes de usar

- A conexão usa [`whatsapp-rust`](https://crates.io/crates/whatsapp-rust), que **não é oficial da Meta**. O número pode ser bloqueado, principalmente com muitos primeiros contatos. Use um número só para prospecção e mantenha os limites de **Ajustes > Ritmo**.
- O CRM recebe e envia enquanto está aberto, inclusive minimizado.
- Quem pede para não receber mensagens é marcado e sai de todas as filas.
- Sem chave do Google Places, a busca usa o OpenStreetMap, em que poucas empresas têm telefone.

## Atualizações

O programa procura versões novas no GitHub ao abrir e a cada 6 horas. Ele baixa em segundo plano, confere o arquivo (SHA-256) e instala quando você fecha ou clica em **Versão pronta**. Leads, conversas e ajustes não mudam. Para desligar: **Ajustes > Sobre**. A versão 0.1.0 não tem essa função: quem a usa precisa baixar a 0.1.1 uma vez pelo site.

## Dados

Tudo fica em `%APPDATA%\Zap Connection`: `crm.db` (leads e conversas), `whatsapp.db` (sessão do aparelho) e `midia`. As chaves ficam no Cofre de Credenciais do Windows. Para fazer backup, feche o programa e copie a pasta. Não compartilhe `whatsapp.db`: ele dá acesso ao seu WhatsApp.

A IA recebe a ficha e a conversa do lead. Com Ollama ou LM Studio, nada sai do computador. Nos outros casos, os dados vão para o provedor escolhido e seguem as regras dele; modelos gratuitos podem usar as conversas para treino.

## Provedores de IA

Claude (padrão), OpenRouter, OpenAI, Google Gemini, Groq, DeepSeek, Mistral, xAI, Ollama, LM Studio ou qualquer endereço compatível com a API da OpenAI. Escolha o provedor e o modelo em **Ajustes > Lumen AI** e use **Testar a IA** antes de ligar o modo automático. O login de assinaturas como Claude Pro e ChatGPT Plus não funciona aqui: é preciso uma chave de API.

## Desenvolver

    cargo run -- --demo
    cargo test
    cargo build --release

Outra pasta de dados: `--dados C:\pasta`. Busca real no OpenStreetMap: `cargo test busca_real -- --ignored`.

| Arquivo | Papel |
| --- | --- |
| `src/rules.rs` | telefones, pontuação, descadastro, CSV |
| `src/db.rs`, `src/crm.rs` | banco SQLite e regras dos leads |
| `src/engine.rs` | fila de envio, IA, retomadas e campanhas |
| `src/wa.rs` | conexão com o WhatsApp e simulador |
| `src/ai.rs`, `src/search.rs` | provedores de IA e busca de empresas |
| `src/update.rs` | atualização pelo GitHub |
| `src/ui/` | telas em egui |

## Licença

© 2026 Lumen Connection. Código sob a [GNU AGPL-3.0](LICENSE): você pode usar, modificar e distribuir, inclusive comercialmente. Quem distribui uma versão modificada, ou a oferece pela internet, precisa liberar o código dela sob a mesma licença. O programa é fornecido sem garantia.

Projeto independente, sem vínculo com o WhatsApp ou a Meta.

Fontes em `assets/`: Geist (OFL) e Lucide (ISC), com as licenças na mesma pasta.
