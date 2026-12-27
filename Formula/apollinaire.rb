class Apollinaire < Formula
  desc "Static art, block lettering and animation as real ASCII text"
  homepage "https://yungsnat.github.io/ApollinaireASCII/"
  version "0.13.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.13.0/apollinaire-v0.13.0-aarch64-apple-darwin.tar.gz"
      sha256 "58aeb6d5cc36158b301083ff9675e7dd7f2842a18cfc344165c2e81ca5ed1f0f"
    end
    on_intel do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.13.0/apollinaire-v0.13.0-x86_64-apple-darwin.tar.gz"
      sha256 "6a749ef269489f17df0c5ad22939b7a1bcb767fba23c2d22e555f2c2d79456ee"
    end
  end
  on_linux do
    on_arm do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.13.0/apollinaire-v0.13.0-aarch64-unknown-linux-musl.tar.gz"
      sha256 "f85a1b41a9621f07ff6d3c3c5c9e23eb36a46ff0caa65788beb070407acc93d9"
    end
    on_intel do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.13.0/apollinaire-v0.13.0-x86_64-unknown-linux-musl.tar.gz"
      sha256 "f85331e5a82b086bf6e3b676c2c68d9a9621036c8e8a8019429649d53345792b"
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
