class Apollinaire < Formula
  desc "Static art, block lettering and animation as real ASCII text"
  homepage "https://yungsnat.github.io/ApollinaireASCII/"
  version "0.11.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.11.0/apollinaire-v0.11.0-aarch64-apple-darwin.tar.gz"
      sha256 "bf762d051eb501f5d74a04441673d591f5b52936e50f937bd4b70bbe2b802930"
    end
    on_intel do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.11.0/apollinaire-v0.11.0-x86_64-apple-darwin.tar.gz"
      sha256 "82158002257b361e6945810f34a3f145c4101e757e4f4787f89f7ab99382b460"
    end
  end
  on_linux do
    on_arm do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.11.0/apollinaire-v0.11.0-aarch64-unknown-linux-musl.tar.gz"
      sha256 "8cbd63a5ca1ed95c0036b3b04abf4b593fcbf6e1695dd30567d2961553994165"
    end
    on_intel do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.11.0/apollinaire-v0.11.0-x86_64-unknown-linux-musl.tar.gz"
      sha256 "af2a4987c78508512ab74fb26b31565981d4dd5072e871fb2efea343c4995349"
    end
  end

  def install
    bin.install "apollinaire"
    man1.install "man/apollinaire.1"
    bash_completion.install "completions/apollinaire.bash" => "apollinaire"
    zsh_completion.install "completions/_apollinaire"
    fish_completion.install "completions/apollinaire.fish"
    doc.install "README.md", "THIRD_PARTY_NOTICES.md", "DEPENDENCY_NOTICES.txt", "LICENSES"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/apollinaire --version")
  end
end
