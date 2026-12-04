import { describe, expect, it } from "vitest";
import { validarSintaxeUrlRemota } from "./validarUrlGit";

describe("validarSintaxeUrlRemota", () => {
  it("aceita URLs HTTPS, SSH e file:// válidas", () => {
    expect(validarSintaxeUrlRemota("https://github.com/acme/cofre.git")).toBeNull();
    expect(validarSintaxeUrlRemota("https://github.com/acme/cofre")).toBeNull();
    expect(validarSintaxeUrlRemota("https://bitbucket.org/acme/projeto.git")).toBeNull();
    expect(validarSintaxeUrlRemota("git@github.com:acme/cofre.git")).toBeNull();
    expect(validarSintaxeUrlRemota("ssh://git@gitlab.acme.com:2222/time/app.git")).toBeNull();
    expect(validarSintaxeUrlRemota("file:///C:/repos/remoto.git")).toBeNull();
  });

  it("rejeita URLs inválidas, links internos e credenciais embutidas", () => {
    expect(validarSintaxeUrlRemota("")).not.toBeNull();
    expect(validarSintaxeUrlRemota("-u=malicioso")).not.toBeNull();
    expect(validarSintaxeUrlRemota("texto solto")).not.toBeNull();
    expect(validarSintaxeUrlRemota("http://github.com/acme/cofre.git")).toContain("HTTPS");
    expect(validarSintaxeUrlRemota("https://user:token@github.com/acme/cofre.git")).toContain("senha ou token");
    expect(validarSintaxeUrlRemota("https://github.com/acme")).toContain("dono e repositório");
    expect(validarSintaxeUrlRemota("https://github.com/acme/cofre/tree/main")).toContain("raiz do repositório");
  });
});
