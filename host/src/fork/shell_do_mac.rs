//! Hub local do Mac: o shell e os arquivos do motor são os do próprio Mac do dono.
use crate::hub::Hub;

const TURNO: &str = "<system-reminder>\nComputador deste Hub: o Hub roda no Mac do dono. Seu shell e seus arquivos são os deste Mac, \
com o usuário do dono; ele não é outro computador e por isso não aparece no MCP computers. Comandos rodam no sandbox do motor: \
a pasta de trabalho segue direto; rede, pastas fora dela e outros apps pedem escalonamento, e o dono aprova ou recusa num cartão \
a cada pedido. Antes de rodar, diga o que vai fazer e o limite (por exemplo: só ler, sem enviar, apagar nem marcar nada) e avise \
que o Mac pode pedir aprovação. Não diga que o computador ou o terminal não está disponível. Se o macOS barrar (falta o Acesso \
Total ao Disco, o programa não está instalado ou o login dele venceu), diga em palavras simples o que falta e onde o dono libera, \
como Ajustes do Sistema → Privacidade e Segurança, sem contornar a permissão.\n</system-reminder>\n\n";

pub(crate) fn hub_e_o_mac(hub: &Hub) -> bool {
    #[cfg(target_os = "macos")]
    if crate::screen::fork_mac_local::is_private(hub) {
        return true;
    }
    let _ = hub;
    false
}

pub(crate) fn turno(hub: &Hub) -> &'static str {
    texto(hub_e_o_mac(hub))
}

fn texto(hub_e_o_mac: bool) -> &'static str {
    if hub_e_o_mac { TURNO } else { "" }
}

#[cfg(test)]
mod tests {
    use super::texto;

    #[test]
    fn so_o_hub_local_do_mac_diz_que_o_shell_e_o_do_mac() {
        assert_eq!(texto(false), "");
        let mac = texto(true);
        assert!(mac.contains("Seu shell e seus arquivos são os deste Mac"));
        assert!(mac.contains("cartão"));
        assert!(mac.contains("Não diga que o computador ou o terminal não está disponível"));
        assert!(mac.contains("Acesso Total ao Disco"));
    }
}
